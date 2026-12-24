//! Deterministic local+remote combined execution helpers.
//!
//! The combined benchmark splits a `matrix_mul` workload by output rows: the
//! local executor computes the top rows while the connected Android worker
//! computes the bottom rows concurrently. Both halves use the same operation
//! implementation and the exact same k-accumulation order, so concatenating
//! the half outputs is bit-identical to executing the full matrix locally.
//!
//! Only `matrix_mul` is split; arbitrary operations are not partitioned.

/// Build a deterministic `matrix_mul` input for an `n x n` matrix pair.
/// `seed` varies values per benchmark run without changing the work shape,
/// avoiding content-addressed memo-cache hits across repeated runs.
pub fn matrix_mul_input_seeded(n: u32, seed: u32) -> Vec<u8> {
    let n_usize = n as usize;
    let mut input = Vec::with_capacity(12 + n_usize * n_usize * 2 * 8);
    for v in [n, n, n] {
        input.extend_from_slice(&v.to_le_bytes());
    }
    for i in 0..(n_usize * n_usize) {
        let idx = (i as u32).wrapping_add(seed.wrapping_mul(31));
        input.extend_from_slice(&(((idx % 17) as f64) * 0.25).to_le_bytes());
    }
    for i in 0..(n_usize * n_usize) {
        let idx = (i as u32).wrapping_add(seed.wrapping_mul(17));
        input.extend_from_slice(&(((idx % 13) as f64) * 0.5).to_le_bytes());
    }
    input
}

/// Parse and validate the `[rows, inner, cols, A, B]` matrix_mul input header
/// and exact byte length.
pub fn parse_matrix_mul_input(input: &[u8]) -> Result<(u32, u32, u32), String> {
    if input.len() < 12 {
        return Err("matrix_mul input shorter than 12-byte header".into());
    }
    let rows = u32::from_le_bytes(input[0..4].try_into().unwrap());
    let inner = u32::from_le_bytes(input[4..8].try_into().unwrap());
    let cols = u32::from_le_bytes(input[8..12].try_into().unwrap());
    let a_elems = (rows as usize)
        .checked_mul(inner as usize)
        .ok_or_else(|| "matrix_mul A dimensions overflow".to_string())?;
    let b_elems = (inner as usize)
        .checked_mul(cols as usize)
        .ok_or_else(|| "matrix_mul B dimensions overflow".to_string())?;
    let expected = 12usize
        .checked_add(
            a_elems
                .checked_mul(8)
                .ok_or_else(|| "matrix_mul A byte size overflow".to_string())?,
        )
        .and_then(|v| {
            v.checked_add(
                b_elems
                    .checked_mul(8)
                    .ok_or_else(|| "matrix_mul B byte size overflow".to_string())
                    .ok()?,
            )
        })
        .ok_or_else(|| "matrix_mul input size overflow".to_string())?;
    if input.len() != expected {
        return Err(format!(
            "matrix_mul input length {} does not match expected {}",
            input.len(),
            expected
        ));
    }
    Ok((rows, inner, cols))
}

/// Split a `matrix_mul` input by output rows into a local top-half input and a
/// remote bottom-half input. Both halves carry the complete B matrix.
pub fn split_matrix_mul_input(
    input: &[u8],
    local_rows: u32,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (rows, inner, cols) = parse_matrix_mul_input(input)?;
    if local_rows == 0 || local_rows >= rows {
        return Err(format!(
            "local_rows {local_rows} must be between 1 and {}",
            rows.saturating_sub(1)
        ));
    }
    let remote_rows = rows - local_rows;
    let a_bytes = (rows as usize)
        .checked_mul(inner as usize)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| "matrix_mul A byte size overflow".to_string())?;
    let b_bytes = (inner as usize)
        .checked_mul(cols as usize)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| "matrix_mul B byte size overflow".to_string())?;
    let a_start = 12usize;
    let b_start = a_start + a_bytes;
    let local_a_bytes = (local_rows as usize)
        .checked_mul(inner as usize)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| "matrix_mul local A byte size overflow".to_string())?;
    let remote_a_bytes = a_bytes - local_a_bytes;
    let b = &input[b_start..b_start + b_bytes];

    let mut local = Vec::with_capacity(12 + local_a_bytes + b_bytes);
    local.extend_from_slice(&local_rows.to_le_bytes());
    local.extend_from_slice(&inner.to_le_bytes());
    local.extend_from_slice(&cols.to_le_bytes());
    local.extend_from_slice(&input[a_start..a_start + local_a_bytes]);
    local.extend_from_slice(b);

    let mut remote = Vec::with_capacity(12 + remote_a_bytes + b_bytes);
    remote.extend_from_slice(&remote_rows.to_le_bytes());
    remote.extend_from_slice(&inner.to_le_bytes());
    remote.extend_from_slice(&cols.to_le_bytes());
    remote.extend_from_slice(&input[a_start + local_a_bytes..a_start + a_bytes]);
    remote.extend_from_slice(b);

    Ok((local, remote))
}

/// Concatenate local top-row output and remote bottom-row output into the full
/// output, validating exact lengths.
pub fn assemble_matrix_mul_output(
    local_output: &[u8],
    remote_output: &[u8],
    local_rows: u32,
    remote_rows: u32,
    cols: u32,
) -> Result<Vec<u8>, String> {
    let local_expected = (local_rows as usize)
        .checked_mul(cols as usize)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| "matrix_mul local output size overflow".to_string())?;
    let remote_expected = (remote_rows as usize)
        .checked_mul(cols as usize)
        .and_then(|v| v.checked_mul(8))
        .ok_or_else(|| "matrix_mul remote output size overflow".to_string())?;
    if local_output.len() != local_expected {
        return Err(format!(
            "local half output length {} != expected {}",
            local_output.len(),
            local_expected
        ));
    }
    if remote_output.len() != remote_expected {
        return Err(format!(
            "remote half output length {} != expected {}",
            remote_output.len(),
            remote_expected
        ));
    }
    let mut full = Vec::with_capacity(local_expected + remote_expected);
    full.extend_from_slice(local_output);
    full.extend_from_slice(remote_output);
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tetramesh_core::OperationId;
    use tetramesh_runtime::WorkloadExecutor;

    #[test]
    fn seeded_matrix_input_is_deterministic_and_varies_by_seed() {
        let a = matrix_mul_input_seeded(8, 1);
        let b = matrix_mul_input_seeded(8, 1);
        let c = matrix_mul_input_seeded(8, 2);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(parse_matrix_mul_input(&a).unwrap(), (8, 8, 8));
    }

    #[test]
    fn split_and_assemble_is_bit_identical_to_full_matrix_mul() {
        let input = matrix_mul_input_seeded(8, 7);
        let (rows, inner, cols) = parse_matrix_mul_input(&input).unwrap();
        let local_rows = rows / 2;
        let remote_rows = rows - local_rows;
        let (local_input, remote_input) = split_matrix_mul_input(&input, local_rows).unwrap();
        assert_eq!(
            parse_matrix_mul_input(&local_input).unwrap(),
            (local_rows, inner, cols)
        );
        assert_eq!(
            parse_matrix_mul_input(&remote_input).unwrap(),
            (remote_rows, inner, cols)
        );

        let executor = WorkloadExecutor::with_mvp_operations();
        let op = OperationId("matrix_mul".into());
        let full = executor.execute(&op, &input).unwrap().output;
        let local = executor.execute(&op, &local_input).unwrap().output;
        let remote = executor.execute(&op, &remote_input).unwrap().output;
        let assembled =
            assemble_matrix_mul_output(&local, &remote, local_rows, remote_rows, cols).unwrap();
        assert_eq!(assembled, full);
    }

    #[test]
    fn invalid_split_and_assemble_inputs_are_rejected() {
        let input = matrix_mul_input_seeded(4, 1);
        assert!(split_matrix_mul_input(&input, 0).is_err());
        assert!(split_matrix_mul_input(&input, 4).is_err());
        assert!(split_matrix_mul_input(&input[..10], 2).is_err());
        let mut bad = input.clone();
        bad.push(0);
        assert!(parse_matrix_mul_input(&bad).is_err());
        assert!(assemble_matrix_mul_output(&[0u8; 8], &[0u8; 8], 2, 2, 2).is_err());
        assert!(assemble_matrix_mul_output(&[0u8; 32], &[0u8; 32], 2, 2, 2).is_ok());
    }
}
