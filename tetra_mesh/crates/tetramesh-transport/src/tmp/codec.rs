//! TMP codec — MessagePack serialisation with optional zlib compression.
//!
//! Implements Section 14.2 (message structure) and Section 14.5 (compression):
//!
//! - The `TmpMessage` is serialised with MessagePack.
//! - When the `COMPRESSED` flag is set, the MessagePack body is compressed with
//!   zlib (level 6) before TLS encryption.

use crate::tmp::messages::{TmpBody, TmpFlags, TmpHeader, TmpMessage};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::Serialize;
use std::io::{Read, Write};

/// Borrowed wire wrapper so encoding a large `JobSubmit` does not clone its
/// input buffer just to adjust the header's COMPRESSED flag.
#[derive(Serialize)]
struct WireMessage<'a> {
    header: TmpHeader,
    body: &'a TmpBody,
}

/// Default compression threshold in bytes (Section 14.5).
pub const DEFAULT_COMPRESSION_THRESHOLD: usize = 4096;

/// Compression level used for the `COMPRESSED` flag (Section 14.5: level 6).
pub const COMPRESSION_LEVEL: u32 = 6;

/// Maximum accepted MessagePack payload size (matches the framing limit).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum accepted decompressed payload size (prevents zlib bombs).
pub const MAX_DECOMPRESSED_BYTES: usize = 64 * 1024 * 1024;

/// Errors surfaced by the codec.
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("serialisation failed: {0}")]
    Serialize(String),
    #[error("deserialisation failed: {0}")]
    Deserialize(String),
    #[error("compression failed: {0}")]
    Compression(String),
    #[error("decompression failed: {0}")]
    Decompression(String),
}

/// Encode a TMP message to MessagePack bytes.
///
/// Applies zlib compression when `compress` is true, setting the `COMPRESSED`
/// flag on the message header accordingly. The caller is responsible for
/// choosing the transport framing (see [`crate::tmp::framing`]).
pub fn encode(msg: &TmpMessage, compress: bool) -> Result<Vec<u8>, CodecError> {
    // Encode the message as-is first (with the flag reflecting our intent),
    // so the receiver knows whether to decompress.
    let mut header = msg.header.clone();
    if compress {
        header.flags |= TmpFlags::COMPRESSED;
    } else {
        header.flags.remove(TmpFlags::COMPRESSED);
    }

    let message = WireMessage {
        header,
        body: &msg.body,
    };

    let serialized = rmp_serde::to_vec(&message)
        .map_err(|e| CodecError::Serialize(e.to_string()))?;
    if serialized.len() > MAX_MESSAGE_BYTES {
        return Err(CodecError::Serialize(format!(
            "encoded message {} bytes exceeds limit {}",
            serialized.len(),
            MAX_MESSAGE_BYTES
        )));
    }

    if compress {
        zlib_compress(&serialized)
    } else {
        Ok(serialized)
    }
}

/// Decode a TMP message from MessagePack bytes.
///
/// Reads the `COMPRESSED` flag from the header; note that the flag lives inside
/// the serialised header, so a compressed payload must be inflated first. To
/// resolve this chicken-and-egg, compression is signalled *out of band* by the
/// framing layer via [`decompress_then_decode`].
pub fn decode(bytes: &[u8]) -> Result<TmpMessage, CodecError> {
    if bytes.is_empty() {
        return Err(CodecError::Deserialize("empty message".into()));
    }
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(CodecError::Deserialize(format!(
            "message {} bytes exceeds limit {}",
            bytes.len(),
            MAX_MESSAGE_BYTES
        )));
    }
    rmp_serde::from_slice(bytes).map_err(|e| CodecError::Deserialize(e.to_string()))
}

/// Decode a message that was compressed at the framing layer: inflate first,
/// then MessagePack-decode.
pub fn decompress_then_decode(bytes: &[u8]) -> Result<TmpMessage, CodecError> {
    decompress_then_decode_with_limit(bytes, MAX_DECOMPRESSED_BYTES)
}

/// Decode a compressed message with an explicit decompressed-size limit.
pub fn decompress_then_decode_with_limit(
    bytes: &[u8],
    max_decompressed: usize,
) -> Result<TmpMessage, CodecError> {
    let inflated = zlib_decompress_limited(bytes, max_decompressed)?;
    decode(&inflated)
}

fn zlib_compress(input: &[u8]) -> Result<Vec<u8>, CodecError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(COMPRESSION_LEVEL));
    encoder
        .write_all(input)
        .map_err(|e| CodecError::Compression(e.to_string()))?;
    encoder
        .finish()
        .map_err(|e| CodecError::Compression(e.to_string()))
}

fn zlib_decompress_limited(input: &[u8], max_len: usize) -> Result<Vec<u8>, CodecError> {
    let mut decoder = ZlibDecoder::new(input);
    let mut out = Vec::new();
    let mut limited = (&mut decoder).take(max_len as u64 + 1);
    limited
        .read_to_end(&mut out)
        .map_err(|e| CodecError::Decompression(e.to_string()))?;
    if out.len() > max_len {
        return Err(CodecError::Decompression(format!(
            "decompressed payload exceeds limit {max_len}"
        )));
    }
    Ok(out)
}

/// Decide whether to compress a payload of `size` bytes given a threshold.
///
/// Section 14.5: compression is beneficial when the payload exceeds the
/// threshold and the combined compression + transmission time beats sending
/// uncompressed. This helper covers the size component of that decision.
pub fn should_compress(size: usize, threshold: usize) -> bool {
    size > threshold
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmp::messages::*;
    use tetramesh_core::{DeviceId, SessionId};
    use uuid::Uuid;

    fn sample_message() -> TmpMessage {
        TmpMessage {
            header: TmpHeader {
                version: 1,
                message_id: Uuid::new_v4(),
                correlation_id: None,
                timestamp: chrono::Utc::now(),
                sender_id: DeviceId("sender".into()),
                recipient_id: DeviceId("recipient".into()),
                session_id: SessionId(Uuid::new_v4()),
                phase_id: 6,
                sequence_number: 42,
                flags: TmpFlags::EXPECT_REPLY,
            },
            body: TmpBody::Heartbeat {
                sequence: 42,
                timestamp: chrono::Utc::now(),
            },
        }
    }

    #[test]
    fn test_roundtrip_uncompressed() {
        let msg = sample_message();
        let encoded = encode(&msg, false).unwrap();
        let decoded = decode(&encoded).unwrap();
        assert_eq!(decoded.header.sequence_number, 42);
        assert!(!decoded.header.flags.contains(TmpFlags::COMPRESSED));
    }

    #[test]
    fn test_roundtrip_compressed_via_flag() {
        let msg = sample_message();
        // Compressed payloads are inflated at the framing layer.
        let encoded = encode(&msg, true).unwrap();
        let decoded = decompress_then_decode(&encoded).unwrap();
        assert_eq!(decoded.header.sequence_number, 42);
        assert!(decoded.header.flags.contains(TmpFlags::COMPRESSED));
    }

    #[test]
    fn test_resource_metrics_roundtrip_with_optional_telemetry() {
        let metrics = ResourceMetrics {
            cpu_usage_pct: Some(37.5),
            per_core_cpu_usage_pct: vec![10.0, 65.0, 0.0, 75.0],
            memory_total_bytes: Some(8 << 30),
            memory_available_bytes: Some(3 << 30),
            memory_usage_pct: Some(62.5),
            network_rx_bytes_s: Some(1234.5),
            network_tx_bytes_s: Some(678.0),
            battery_pct: Some(88),
            thermal_state: Some(ThermalState::Normal),
            temperature_c: Some(31.5),
            active_jobs: 1,
            completed_jobs: 7,
            failed_jobs: 0,
            execution_time_ms: 420,
        };
        let msg = TmpMessage {
            header: sample_message().header,
            body: TmpBody::ResourceResponse { metrics },
        };
        let encoded = encode(&msg, false).unwrap();
        let decoded = decode(&encoded).unwrap();
        match decoded.body {
            TmpBody::ResourceResponse { metrics } => {
                assert_eq!(metrics.cpu_usage_pct, Some(37.5));
                assert_eq!(metrics.per_core_cpu_usage_pct.len(), 4);
                assert_eq!(metrics.memory_usage_pct, Some(62.5));
                assert_eq!(metrics.temperature_c, Some(31.5));
                assert_eq!(metrics.completed_jobs, 7);
                assert_eq!(metrics.execution_time_ms, 420);
            }
            other => panic!("unexpected body: {other:?}"),
        }
    }

    #[test]
    fn test_missing_resource_metrics_fields_decode_as_unavailable() {
        // Simulates an older worker that only sends the original fields.
        let legacy = serde_json::json!({
            "cpu_usage_pct": 12.0,
            "memory_available_bytes": 4096,
            "network_rx_bytes_s": 0.0,
            "network_tx_bytes_s": 0.0,
            "battery_pct": 50,
            "thermal_state": "Normal"
        });
        let metrics: ResourceMetrics = serde_json::from_value(legacy).unwrap();
        assert_eq!(metrics.cpu_usage_pct, Some(12.0));
        assert_eq!(metrics.memory_available_bytes, Some(4096));
        assert!(metrics.per_core_cpu_usage_pct.is_empty());
        assert!(metrics.memory_total_bytes.is_none());
        assert!(metrics.memory_usage_pct.is_none());
        assert!(metrics.temperature_c.is_none());
        assert_eq!(metrics.completed_jobs, 0);
    }

    #[test]
    fn test_should_compress() {
        assert!(!should_compress(100, 4096));
        assert!(should_compress(5000, 4096));
    }

    #[test]
    fn test_decode_rejects_garbage() {
        assert!(decode(&[0xff, 0x00, 0x12]).is_err());
        assert!(decode(&[]).is_err());
    }

    #[test]
    fn test_decode_never_panics_on_arbitrary_bytes() {
        let mut state = 0x9e3779b97f4a7c15u64;
        for len in 0..128usize {
            let mut bytes = vec![0u8; len];
            for b in &mut bytes {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *b = state as u8;
            }
            let _ = decode(&bytes);
        }
    }

    #[test]
    fn test_decompression_limit_rejects_zip_bomb() {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
        encoder.write_all(&vec![0u8; 10_000]).unwrap();
        let bomb = encoder.finish().unwrap();
        let err = decompress_then_decode_with_limit(&bomb, 128).unwrap_err();
        assert!(matches!(err, CodecError::Decompression(_)));
    }

    #[test]
    fn test_large_job_submit_roundtrip_without_body_clone() {
        let input = vec![0xABu8; 4 * 1024 * 1024];
        let msg = TmpMessage {
            header: TmpHeader {
                version: 1,
                message_id: Uuid::new_v4(),
                correlation_id: None,
                timestamp: chrono::Utc::now(),
                sender_id: DeviceId("desktop".into()),
                recipient_id: DeviceId("phone".into()),
                session_id: SessionId(Uuid::new_v4()),
                phase_id: 6,
                sequence_number: 7,
                flags: TmpFlags::EXPECT_REPLY,
            },
            body: TmpBody::JobSubmit {
                job: crate::tmp::messages::JobPayload {
                    job_id: tetramesh_core::JobId(Uuid::new_v4()),
                    operation: tetramesh_core::OperationId("matrix_mul".into()),
                    input_data: input,
                    resource_budget: tetramesh_core::ResourceBudget {
                        cpu_time_ms: 5_000,
                        memory_bytes: 4 * 1024 * 1024,
                        output_size_bytes: 2 * 1024 * 1024,
                    },
                    priority: 128,
                    execution_deadline: std::time::Duration::from_secs(30),
                    retry_budget: 1,
                },
            },
        };
        let encoded = encode(&msg, false).unwrap();
        assert!(encoded.len() > 4 * 1024 * 1024);
        let decoded = decode(&encoded).unwrap();
        match decoded.body {
            TmpBody::JobSubmit { job } => {
                assert_eq!(job.input_data.len(), 4 * 1024 * 1024);
                assert_eq!(job.input_data[0], 0xAB);
            }
            other => panic!("unexpected body: {other:?}"),
        }
    }

    #[test]
    fn test_decode_rejects_oversized_payload() {
        let too_big = vec![0u8; MAX_MESSAGE_BYTES + 1];
        assert!(matches!(decode(&too_big), Err(CodecError::Deserialize(_))));
    }
}
