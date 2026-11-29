use crate::{NetError, NetResult};
use flowkvm_protocol::{decode_frame, encode_frame, Frame, Header, Message, HEADER_LEN};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Reads validated frames. The header is validated before the payload is read, so a hostile
/// peer cannot make us allocate more than the per-type limit.
pub struct FrameReader<R> {
    inner: R,
    payload: Vec<u8>,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            payload: Vec::with_capacity(256),
        }
    }

    pub async fn read_frame(&mut self) -> NetResult<Frame> {
        let mut hb = [0u8; HEADER_LEN];
        match self.inner.read_exact(&mut hb).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Err(NetError::Closed)
            }
            Err(e) => return Err(e.into()),
        }
        let header = Header::decode(&hb)?;
        self.payload.clear();
        self.payload.resize(header.payload_len as usize, 0);
        self.inner.read_exact(&mut self.payload).await?;
        let frame = decode_frame(&header, &self.payload)?;
        // Don't keep a large clipboard buffer around.
        if self.payload.capacity() > 64 * 1024 {
            self.payload = Vec::with_capacity(256);
        }
        Ok(frame)
    }

    pub fn into_inner(self) -> R {
        self.inner
    }
}

/// Batching frame writer. `push` encodes into an internal buffer; `flush` writes everything
/// queued with a single `write_all` (one TLS record batch) and flushes.
pub struct FrameWriter<W> {
    inner: W,
    buf: Vec<u8>,
    session_id: u64,
    next_seq: u64,
    queued: usize,
}

impl<W: AsyncWrite + Unpin> FrameWriter<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            buf: Vec::with_capacity(4096),
            session_id: 0,
            next_seq: 1,
            queued: 0,
        }
    }

    /// Set the session id for subsequent frames and restart the sequence at 1.
    pub fn set_session(&mut self, session_id: u64) {
        self.session_id = session_id;
        self.next_seq = 1;
    }

    pub fn session_id(&self) -> u64 {
        self.session_id
    }

    /// Queue a frame. Returns its sequence number.
    pub fn push(&mut self, msg: &Message) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        encode_frame(self.session_id, seq, msg, &mut self.buf);
        self.queued += 1;
        seq
    }

    pub fn queued(&self) -> usize {
        self.queued
    }

    pub fn buffered_bytes(&self) -> usize {
        self.buf.len()
    }

    pub async fn flush(&mut self) -> NetResult<usize> {
        if self.buf.is_empty() {
            return Ok(0);
        }
        self.inner.write_all(&self.buf).await?;
        self.inner.flush().await?;
        let n = self.queued;
        self.buf.clear();
        if self.buf.capacity() > 256 * 1024 {
            self.buf = Vec::with_capacity(4096);
        }
        self.queued = 0;
        Ok(n)
    }

    /// Push and flush one message.
    pub async fn send(&mut self, msg: &Message) -> NetResult<u64> {
        let seq = self.push(msg);
        self.flush().await?;
        Ok(seq)
    }

    pub async fn shutdown(&mut self) -> NetResult<()> {
        let _ = self.flush().await;
        self.inner.shutdown().await?;
        Ok(())
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flowkvm_protocol::{KeyEvent, MouseMove, MoveMode};

    #[tokio::test]
    async fn write_batch_read_back_in_order() {
        let (a, b) = tokio::io::duplex(1 << 16);
        let mut w = FrameWriter::new(a);
        let mut r = FrameReader::new(b);
        w.set_session(42);
        for i in 0..500 {
            w.push(&Message::MouseMove(MouseMove {
                mode: MoveMode::Absolute,
                x: i,
                y: i * 2,
            }));
        }
        w.push(&Message::Key(KeyEvent {
            vk: 0x41,
            scan: 0x1e,
            up: false,
            extended: false,
        }));
        assert_eq!(w.flush().await.unwrap(), 501);
        for i in 0..500 {
            let f = r.read_frame().await.unwrap();
            assert_eq!(f.session_id, 42);
            assert_eq!(f.seq, i as u64 + 1);
        }
        let f = r.read_frame().await.unwrap();
        assert!(matches!(f.message, Message::Key(_)));
        drop(w);
        assert!(matches!(r.read_frame().await, Err(NetError::Closed)));
    }

    #[tokio::test]
    async fn oversized_header_is_rejected_without_reading_payload() {
        use tokio::io::AsyncWriteExt;
        let (mut a, b) = tokio::io::duplex(1024);
        let mut r = FrameReader::new(b);
        let mut h = [0u8; HEADER_LEN];
        h[0] = 1;
        h[1] = 0x31; // clipboard
        h[4..8].copy_from_slice(&(u32::MAX).to_le_bytes());
        a.write_all(&h).await.unwrap();
        assert!(matches!(r.read_frame().await, Err(NetError::Protocol(_))));
    }
}
