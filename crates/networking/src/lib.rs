//! Networking for FlowKVM.
//!
//! * [`framed`] — frame reader/writer over any async byte stream (batching writer).
//! * [`transport`] — the [`transport::Transport`] abstraction and the TCP + TLS 1.3 implementation.
//! * [`backoff`] — exponential backoff with jitter.
//! * [`discovery`] — UDP LAN beacons (host announces, client listens).

pub mod backoff;
pub mod discovery;
pub mod framed;
pub mod relay;
pub mod transport;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("protocol: {0}")]
    Protocol(#[from] flowkvm_protocol::ProtocolError),
    #[error("tls: {0}")]
    Tls(#[from] rustls::Error),
    #[error("connection closed by peer")]
    Closed,
    #[error("timed out")]
    Timeout,
    #[error("peer did not present a certificate")]
    NoPeerCertificate,
    #[error("{0}")]
    Other(String),
}

pub type NetResult<T> = Result<T, NetError>;

/// Human-oriented diagnosis of a connection failure (shown in the UI).
pub fn diagnose(err: &NetError) -> &'static str {
    use std::io::ErrorKind::*;
    match err {
        NetError::Io(e) => match e.kind() {
            ConnectionRefused => "Connection refused: FlowKVM is not running on the host, wrong port, or the host firewall actively rejected it.",
            TimedOut | WouldBlock => "Timed out: wrong IP address, host asleep, or a firewall is silently dropping packets (allow TCP 47800 on the host).",
            HostUnreachable | NetworkUnreachable => "Network unreachable: check the cable / network interface and that both PCs are on the same LAN.",
            ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof => "Connection dropped by the peer or the network.",
            AddrInUse => "Port already in use: another FlowKVM instance may be running.",
            AddrNotAvailable => "The selected network interface address is not available.",
            PermissionDenied => "Permission denied by the operating system or firewall policy.",
            _ => "Network I/O error.",
        },
        NetError::Timeout => "Timed out: wrong IP address, host asleep, or a firewall is silently dropping packets (allow TCP 47800 on the host).",
        NetError::Tls(_) => "TLS handshake failed: the peer is not a compatible FlowKVM build.",
        NetError::Protocol(_) => "Protocol error: version mismatch or corrupted data.",
        NetError::Closed => "Connection closed by the peer.",
        NetError::NoPeerCertificate => "Peer did not present a certificate.",
        NetError::Other(_) => "Connection error.",
    }
}
