//! Deterministic fuzz/property targets for TetraMesh decoders (Section 39.5).
//!
//! The architecture lists TMP message deserialisation, capability response
//! parsing, job payload deserialisation, and configuration file parsing as fuzz
//! targets. Because the environment must not install `cargo-fuzz`/`libfuzzer`
//! packages, this crate provides the same entry points as pure functions plus a
//! deterministic pseudo-random corpus driver. Each target must never panic on
//! arbitrary bytes.

use tetramesh_core::{DeviceId, JobId, OperationId, ResourceBudget};
use tetramesh_transport::tmp::{
    codec, framing, DeviceCapabilities, JobPayload, TmpMessage,
};

/// Target 1: arbitrary bytes into TMP message decode must never panic.
pub fn fuzz_tmp_message_deserialize(data: &[u8]) {
    let _ = codec::decode(data);
}

/// Target 2: arbitrary bytes into capability response (MessagePack/JSON-ish)
/// decode must never panic.
pub fn fuzz_capability_response_parse(data: &[u8]) {
    let _ = serde_json::from_slice::<DeviceCapabilities>(data);
    let _ = rmp_serde::from_slice::<DeviceCapabilities>(data);
}

/// Target 3: arbitrary bytes into job payload decode must never panic.
pub fn fuzz_job_payload_deserialize(data: &[u8]) {
    let _ = serde_json::from_slice::<JobPayload>(data);
    let _ = rmp_serde::from_slice::<JobPayload>(data);
}

/// Target 4: arbitrary bytes into frame-length validation must never panic and
/// must reject over-limit or zero-length frames.
pub fn fuzz_frame_length(data: &[u8]) {
    if data.len() >= 4 {
        let len = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
        let _ = framing::validate_length(len);
    }
}

/// Target 5: arbitrary bytes into registry JSON parse must never panic.
pub fn fuzz_registry_json(data: &[u8]) {
    let _ = serde_json::from_slice::<serde_json::Value>(data);
}

/// Run every target over a deterministic xorshift corpus of `iterations`
/// pseudo-random byte buffers (lengths 0..=512 plus boundary sizes).
pub fn run_deterministic_corpus(iterations: usize) -> usize {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut executed = 0usize;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let boundary_lengths = [0usize, 1, 2, 3, 4, 7, 8, 15, 16, 31, 64, 255, 256, 512];
    for i in 0..iterations {
        let len = if i < boundary_lengths.len() {
            boundary_lengths[i]
        } else {
            (next_u64() % 513) as usize
        };
        let mut buf = vec![0u8; len];
        for byte in buf.iter_mut() {
            *byte = (next_u64() & 0xff) as u8;
        }
        fuzz_tmp_message_deserialize(&buf);
        fuzz_capability_response_parse(&buf);
        fuzz_job_payload_deserialize(&buf);
        fuzz_frame_length(&buf);
        fuzz_registry_json(&buf);
        executed += 1;
    }
    executed
}

/// Construct a valid JobPayload for round-trip property checks.
pub fn sample_job_payload() -> JobPayload {
    JobPayload {
        job_id: JobId(uuid::Uuid::nil()),
        operation: OperationId("sha256".into()),
        input_data: b"fuzz sample".to_vec(),
        resource_budget: ResourceBudget {
            cpu_time_ms: 100,
            memory_bytes: 1024,
            output_size_bytes: 64,
        },
        priority: 100,
        execution_deadline: std::time::Duration::from_secs(5),
        retry_budget: 1,
    }
}

/// Construct a valid TMP message for round-trip property checks.
pub fn sample_tmp_message() -> TmpMessage {
    use tetramesh_transport::tmp::{TmpBody, TmpFlags, TmpHeader};
    TmpMessage {
        header: TmpHeader {
            version: 1,
            message_id: uuid::Uuid::nil(),
            correlation_id: None,
            timestamp: chrono::Utc::now(),
            sender_id: DeviceId("fuzz-a".into()),
            recipient_id: DeviceId("fuzz-b".into()),
            session_id: tetramesh_core::SessionId(uuid::Uuid::nil()),
            phase_id: 0,
            sequence_number: 1,
            flags: TmpFlags::NONE,
        },
        body: TmpBody::Heartbeat {
            sequence: 1,
            timestamp: chrono::Utc::now(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_corpus_never_panics() {
        let executed = run_deterministic_corpus(2_000);
        assert_eq!(executed, 2_000);
    }

    #[test]
    fn tmp_and_job_roundtrip_properties() {
        let msg = sample_tmp_message();
        let encoded = codec::encode(&msg, false).unwrap();
        let decoded = codec::decode(&encoded).unwrap();
        assert_eq!(decoded.header.version, msg.header.version);

        let job = sample_job_payload();
        let encoded = rmp_serde::to_vec(&job).unwrap();
        let decoded: JobPayload = rmp_serde::from_slice(&encoded).unwrap();
        assert_eq!(decoded.operation.0, "sha256");
        assert_eq!(decoded.input_data, b"fuzz sample");
    }

    #[test]
    fn frame_length_validation_rejects_invalid_lengths() {
        assert!(framing::validate_length(u32::MAX).is_err());
        assert!(framing::validate_length(framing::MAX_FRAME_LEN).is_ok());
    }
}
