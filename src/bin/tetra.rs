//! `Tetra` — user-facing Tetra language CLI.

use std::process::ExitCode;

fn main() -> ExitCode {
    tetra::cli::run_from_env()
}
