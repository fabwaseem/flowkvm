//! Transport abstraction. v1 ships TCP + TLS 1.3 only.
//!
//! A future experiment (UDP for mouse motion, TCP for everything else) would add a second
//! implementation; the session layer only depends on [`Connected`] byte streams.

use crate::{NetError, NetResult};
use flowkvm_security::{fingerprint, Fingerprint};
use rustls::pki_types::ServerName;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
pub use tokio_rustls::TlsAcceptor;
use tokio_rustls::TlsConnector;

/// An established, encrypted connection plus what we learned about the peer.
pub struct Connected<S> {
    pub stream: S,
    pub peer_addr: SocketAddr,
    pub local_addr: SocketAddr,
    /// SHA-256 of the peer's DER certificate as observed in the TLS handshake.
    pub peer_fingerprint: Fingerprint,
}

/// Something that can produce encrypted byte streams.
pub trait Transport: Send + Sync + 'static {
    type Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static;
    fn connect(
        &self,
        addr: SocketAddr,
    ) -> impl std::future::Future<Output = NetResult<Connected<Self::Stream>>> + Send;
}

pub type ClientTls = tokio_rustls::client::TlsStream<TcpStream>;
pub type ServerTls = tokio_rustls::server::TlsStream<TcpStream>;

fn tune(sock: &TcpStream) -> std::io::Result<()> {
    // Latency over throughput: never wait to coalesce small input frames.
    sock.set_nodelay(true)?;
    // Mark the traffic as interactive (DSCP EF / "voice"). Wi-Fi (WMM) sends such frames from
    // its highest-priority queue, ahead of downloads and video on the same network. Best effort:
    // ignored where the OS or network does not use it.
    let s = socket2::SockRef::from(sock);
    match sock.local_addr() {
        Ok(std::net::SocketAddr::V4(_)) => {
            let _ = s.set_tos_v4(0xB8);
        }
        Ok(std::net::SocketAddr::V6(_)) => {
            #[cfg(not(windows))]
            let _ = s.set_tclass_v6(0xB8);
        }
        Err(_) => {}
    }
    Ok(())
}

/// TCP + TLS 1.3 client transport.
#[derive(Clone)]
pub struct TcpTlsTransport {
    config: Arc<rustls::ClientConfig>,
    connect_timeout: Duration,
}

impl TcpTlsTransport {
    pub fn new(config: Arc<rustls::ClientConfig>, connect_timeout: Duration) -> Self {
        Self {
            config,
            connect_timeout,
        }
    }
}

impl TcpTlsTransport {
    /// TLS over a connection made some other way (through a relay); `peer_addr` is what is
    /// shown for the other PC.
    pub async fn connect_stream(
        &self,
        tcp: TcpStream,
        peer_addr: SocketAddr,
    ) -> NetResult<Connected<ClientTls>> {
        tune(&tcp)?;
        tokio::time::timeout(self.connect_timeout * 3, self.handshake(tcp, peer_addr))
            .await
            .map_err(|_| NetError::Timeout)?
    }

    async fn handshake(&self, tcp: TcpStream, addr: SocketAddr) -> NetResult<Connected<ClientTls>> {
        let local_addr = tcp.local_addr()?;
        let connector = TlsConnector::from(self.config.clone());
        let name = ServerName::try_from(flowkvm_security::TLS_SERVER_NAME)
            .map_err(|e| NetError::Other(e.to_string()))?;
        let tls = connector.connect(name, tcp).await?;
        let peer_fingerprint = {
            let (_, conn) = tls.get_ref();
            let certs = conn
                .peer_certificates()
                .ok_or(NetError::NoPeerCertificate)?;
            fingerprint(certs.first().ok_or(NetError::NoPeerCertificate)?)
        };
        Ok(Connected {
            stream: tls,
            peer_addr: addr,
            local_addr,
            peer_fingerprint,
        })
    }
}

impl Transport for TcpTlsTransport {
    type Stream = ClientTls;

    async fn connect(&self, addr: SocketAddr) -> NetResult<Connected<ClientTls>> {
        let fut = async {
            let tcp = TcpStream::connect(addr).await?;
            tune(&tcp)?;
            self.handshake(tcp, addr).await
        };
        tokio::time::timeout(self.connect_timeout, fut)
            .await
            .map_err(|_| NetError::Timeout)?
    }
}

/// TCP + TLS 1.3 listener.
pub struct TlsListener {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    handshake_timeout: Duration,
}

impl TlsListener {
    pub async fn bind(
        addr: SocketAddr,
        config: Arc<rustls::ServerConfig>,
        handshake_timeout: Duration,
    ) -> NetResult<Self> {
        let listener = TcpListener::bind(addr).await?;
        Ok(Self {
            listener,
            acceptor: TlsAcceptor::from(config),
            handshake_timeout,
        })
    }

    pub fn local_addr(&self) -> NetResult<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Accept a raw TCP connection (fast); call [`TlsListener::handshake`] in a separate task so a
    /// slow peer cannot block the accept loop.
    pub async fn accept_tcp(&self) -> NetResult<(TcpStream, SocketAddr)> {
        let (s, a) = self.listener.accept().await?;
        tune(&s)?;
        Ok((s, a))
    }

    pub fn acceptor(&self) -> (TlsAcceptor, Duration) {
        (self.acceptor.clone(), self.handshake_timeout)
    }
}

/// Complete the server side TLS handshake.
pub async fn server_handshake(
    acceptor: TlsAcceptor,
    timeout: Duration,
    tcp: TcpStream,
    peer_addr: SocketAddr,
) -> NetResult<Connected<ServerTls>> {
    let local_addr = tcp.local_addr()?;
    let tls = tokio::time::timeout(timeout, acceptor.accept(tcp))
        .await
        .map_err(|_| NetError::Timeout)??;
    let peer_fingerprint = {
        let (_, conn) = tls.get_ref();
        let certs = conn
            .peer_certificates()
            .ok_or(NetError::NoPeerCertificate)?;
        fingerprint(certs.first().ok_or(NetError::NoPeerCertificate)?)
    };
    Ok(Connected {
        stream: tls,
        peer_addr,
        local_addr,
        peer_fingerprint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framed::{FrameReader, FrameWriter};
    use flowkvm_protocol::Message;
    use flowkvm_security::{client_config, server_config, DeviceIdentity};

    #[tokio::test]
    async fn mutual_tls13_roundtrip_exposes_peer_fingerprints() {
        let host_id = DeviceIdentity::generate().unwrap();
        let client_id = DeviceIdentity::generate().unwrap();
        let listener = TlsListener::bind(
            "127.0.0.1:0".parse().unwrap(),
            server_config(&host_id).unwrap(),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        let addr = listener.local_addr().unwrap();
        let expect_client_fp = client_id.fingerprint;
        let server = tokio::spawn(async move {
            let (tcp, peer) = listener.accept_tcp().await.unwrap();
            let (acc, t) = listener.acceptor();
            let c = server_handshake(acc, t, tcp, peer).await.unwrap();
            assert_eq!(c.peer_fingerprint, expect_client_fp);
            let proto = c.stream.get_ref().1.protocol_version();
            assert_eq!(proto, Some(rustls::ProtocolVersion::TLSv1_3));
            let (r, w) = tokio::io::split(c.stream);
            let mut r = FrameReader::new(r);
            let mut w = FrameWriter::new(w);
            let f = r.read_frame().await.unwrap();
            if let Message::Heartbeat { t_us } = f.message {
                w.send(&Message::Heartbeat { t_us: t_us + 1 })
                    .await
                    .unwrap();
            }
        });
        let t = TcpTlsTransport::new(client_config(&client_id).unwrap(), Duration::from_secs(5));
        let c = t.connect(addr).await.unwrap();
        assert_eq!(c.peer_fingerprint, host_id.fingerprint);
        let (r, w) = tokio::io::split(c.stream);
        let mut r = FrameReader::new(r);
        let mut w = FrameWriter::new(w);
        w.send(&Message::Heartbeat { t_us: 41 }).await.unwrap();
        let f = r.read_frame().await.unwrap();
        assert_eq!(f.message, Message::Heartbeat { t_us: 42 });
        server.await.unwrap();
    }

    #[tokio::test]
    async fn connect_refused_is_reported() {
        let id = DeviceIdentity::generate().unwrap();
        // Bind then drop to obtain a closed port.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let t = TcpTlsTransport::new(client_config(&id).unwrap(), Duration::from_secs(2));
        let err = t.connect(addr).await.err().unwrap();
        assert!(
            crate::diagnose(&err).contains("refused")
                || crate::diagnose(&err).contains("Timed out")
        );
    }
}
