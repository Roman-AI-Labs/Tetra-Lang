//! Deterministic fuzz/property runner (Section 39.5).
//!
//! Runs the decoder targets over a reproducible pseudo-random corpus and exits
//! non-zero if any target panics.

fn main() {
    let iterations = std::env::args()
        .nth(1)
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(10_000);
    let executed = tetramesh_fuzz::run_deterministic_corpus(iterations);
    println!(
        "tetramesh-fuzz: {executed} deterministic corpus iterations completed without panic"
    );
}
