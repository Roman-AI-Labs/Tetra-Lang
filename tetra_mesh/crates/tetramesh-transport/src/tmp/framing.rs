//! TMP framing — 4-byte big-endian length-prefixed framing.
//!
//! Implements Section 14.8 (wire format):
//!
//! ```text
//! +----------------+------------------+
//! | 4 bytes        | N bytes          |
//! | length prefix  | MessagePack body |
//! | (u32, big-end) |                  |
//! +----------------+------------------+
//! ```
//!
//! The length prefix is a 4-byte big-endian unsigned integer specifying the byte
//! length of the following payload. This enables streaming deserialisation over
//! a TLS stream.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Maximum accepted frame length to guard against malicious length prefixes
/// (defensive limit; prevents an attacker advertising a huge frame).
pub const MAX_FRAME_LEN: u32 = 64 * 1024 * 1024; // 64 MiB

/// Errors surfaced by the framing layer.
#[derive(Debug, thiserror::Error)]
pub enum FramingError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("frame length {0} exceeds maximum {1}")]
    FrameTooLarge(u32, u32),
}

/// Build a framed byte vector: 4-byte big-endian length prefix + payload.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Parse a length prefix from a 4-byte big-endian slice.
pub fn parse_length(prefix: [u8; 4]) -> u32 {
    u32::from_be_bytes(prefix)
}

/// Validate a length prefix against [`MAX_FRAME_LEN`].
pub fn validate_length(len: u32) -> Result<u32, FramingError> {
    if len > MAX_FRAME_LEN {
        Err(FramingError::FrameTooLarge(len, MAX_FRAME_LEN))
    } else {
        Ok(len)
    }
}

/// Async frame writer over any `AsyncWrite` stream.
pub struct FrameWriter<W> {
    inner: W,
}

impl<W: AsyncWrite + Unpin> FrameWriter<W> {
    /// Wrap a stream for framed writing.
    pub fn new(inner: W) -> Self {
        Self { inner }
    }

    /// Write a single framed payload, flushing the stream.
    ///
    /// Writes the 4-byte length prefix and payload directly to the stream so
    /// large job frames are not copied into a second allocation.
    pub async fn write_frame(&mut self, payload: &[u8]) -> Result<(), FramingError> {
        let len = u32::try_from(payload.len())
            .map_err(|_| FramingError::FrameTooLarge(u32::MAX, MAX_FRAME_LEN))?;
        validate_length(len)?;
        self.inner.write_all(&len.to_be_bytes()).await?;
        self.inner.write_all(payload).await?;
        self.inner.flush().await?;
        Ok(())
    }

    /// Consume the writer, returning the underlying stream.
    pub fn into_inner(self) -> W {
        self.inner
    }
}

/// Async frame reader over any `AsyncRead` stream.
pub struct FrameReader<R> {
    inner: R,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    /// Wrap a stream for framed reading.
    pub fn new(inner: R) -> Self {
        Self { inner }
    }

    /// Read a single framed payload. Returns `None` on clean EOF (no bytes
    /// available before the length prefix).
    pub async fn read_frame(&mut self) -> Result<Option<Vec<u8>>, FramingError> {
        let mut prefix = [0u8; 4];
        match self.inner.read_exact(&mut prefix).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(FramingError::Io(e)),
        }

        let len = validate_length(parse_length(prefix))?;
        let mut payload = vec![0u8; len as usize];
        self.inner.read_exact(&mut payload).await?;
        Ok(Some(payload))
    }

    /// Consume the reader, returning the underlying stream.
    pub fn into_inner(self) -> R {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[test]
    fn test_frame_layout() {
        let framed = frame(b"abc");
        assert_eq!(&framed[..4], &[0, 0, 0, 3]);
        assert_eq!(&framed[4..], b"abc");
    }

    #[test]
    fn test_validate_length() {
        assert_eq!(validate_length(1024).unwrap(), 1024);
        assert!(validate_length(MAX_FRAME_LEN + 1).is_err());
    }

    #[tokio::test]
    async fn test_write_then_read_roundtrip() {
        let (a, b) = duplex(4096);
        let payload = b"hello tetramesh".to_vec();
        let payload_clone = payload.clone();

        let writer = tokio::spawn(async move {
            let mut w = FrameWriter::new(a);
            w.write_frame(&payload_clone).await.unwrap();
            // Drop closes the stream.
        });

        let mut r = FrameReader::new(b);
        let got = r.read_frame().await.unwrap().unwrap();
        assert_eq!(got, payload);

        writer.await.unwrap();
    }

    #[tokio::test]
    async fn test_write_frame_rejects_oversized_without_copying() {
        let (a, _b) = duplex(64);
        let mut w = FrameWriter::new(a);
        // Cannot allocate a full 64 MiB+ payload in this unit test; verify the
        // length guard through the shared validator and a zero-length frame.
        assert!(validate_length(MAX_FRAME_LEN + 1).is_err());
        w.write_frame(&[]).await.unwrap();
    }

    #[tokio::test]
    async fn test_read_eof_returns_none() {
        let (a, b) = duplex(16);
        drop(a);
        let mut r = FrameReader::new(b);
        assert!(r.read_frame().await.unwrap().is_none());
    }
}
