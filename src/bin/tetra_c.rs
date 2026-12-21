//! Tetra compiler CLI
//!
//! Compiles Tetra source files (`.tetra`) to Rust source code:
//!   tetra-c <input.tetra> [output.rs]
//!
//! Pipeline: lex -> parse -> type check -> codegen

use std::env;
use std::fs;
use std::process::ExitCode;

use tetra::compiler::parser::Parser;
use tetra::compiler::typechecker::TypeChecker;
use tetra::compiler::codegen::CodeGenerator;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: tetra-c <input.tetra> [output.rs]");
        eprintln!();
        eprintln!("Compiles a Tetra source file to Rust source code.");
        return ExitCode::from(2);
    }

    let input_path = &args[1];
    let output_path = if args.len() > 2 {
        args[2].clone()
    } else {
        input_path.trim_end_matches(".tetra").to_string() + ".rs"
    };

    // Read the source file
    let source = match fs::read_to_string(input_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: could not read '{}': {}", input_path, e);
            return ExitCode::from(2);
        }
    };

    // Parse
    let mut parser = Parser::new(&source);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(errors) => {
            eprintln!("error: parse failed for '{}':", input_path);
            for err in &errors {
                eprintln!("  {}", err);
            }
            return ExitCode::from(1);
        }
    };

    // Type check
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&program) {
        eprintln!("error: type check failed for '{}':", input_path);
        eprintln!("  {}", err);
        return ExitCode::from(1);
    }

    // Generate Rust code
    let mut generator = CodeGenerator::new();
    let rust_code = generator.generate(&program);

    // Write output
    if let Err(e) = fs::write(&output_path, rust_code) {
        eprintln!("error: could not write '{}': {}", output_path, e);
        return ExitCode::from(2);
    }

    println!("Compiled {} -> {}", input_path, output_path);
    ExitCode::SUCCESS
}
