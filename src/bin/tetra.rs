// src/bin/tetra.rs
// Minimal `tetra` CLI wrapper providing `tetra run <file.tetra>`

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, exit};

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: tetra <file.tetra> | tetra run <file.tetra>");
        exit(1);
    }

    let tetra_file = if args.len() >= 3 && args[1] == "run" {
        &args[2]
    } else {
        &args[1]
    };

    if !tetra_file.ends_with(".tetra") {
        eprintln!("Error: expected a .tetra file, got '{}'", tetra_file);
        exit(1);
    }

    // Create temp files
    let base = Path::new(tetra_file).file_stem().unwrap().to_string_lossy();
    let rs_file = format!("/tmp/{}_temp.rs", base);
    let bin_file = format!("/tmp/{}_temp_bin", base);

    // Step 1: Compile .tetra -> .rs (tetra_c resolved from PATH)
    let status = Command::new("tetra_c")
        .args([tetra_file, &rs_file])
        .status();
    if status.is_err() || !status.unwrap().success() {
        eprintln!("Error: tetra_c failed on '{}'", tetra_file);
        cleanup(&rs_file, &bin_file);
        exit(1);
    }

    // Step 2: Compile .rs -> binary
    let status = Command::new("rustc")
        .args(["-O", "--edition", "2021", "-A", "unused", &rs_file, "-o", &bin_file])
        .status();
    if status.is_err() || !status.unwrap().success() {
        eprintln!("Error: rustc failed to compile generated Rust");
        cleanup(&rs_file, &bin_file);
        exit(1);
    }

    // Step 3: Run the binary
    let status = Command::new(&bin_file).status();
    let exit_code = match status {
        Ok(s) if s.success() => 0,
        Ok(s) => s.code().unwrap_or(1),
        Err(_) => {
            eprintln!("Error: failed to execute generated binary");
            1
        }
    };

    cleanup(&rs_file, &bin_file);
    exit(exit_code);
}

fn cleanup(rs: &str, bin: &str) {
    let _ = fs::remove_file(rs);
    let _ = fs::remove_file(bin);
}