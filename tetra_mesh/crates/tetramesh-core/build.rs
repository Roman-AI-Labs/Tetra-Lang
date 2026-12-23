//! Build-time integration with the genuine Tetra-Lang compiler.
//!
//! Reads `resources/tetramesh_tetra_phase.tetra`, runs the Tetra-Lang parser,
//! typechecker, and Rust code generator (from the unmodified sibling `tetra`
//! crate), strips file-level inner attributes so the generated code can be
//! included inside a Rust module, and appends public wrappers.

use std::env;
use std::fs;
use std::path::PathBuf;

use tetra::compiler::codegen::CodeGenerator;
use tetra::compiler::parser::Parser;
use tetra::compiler::typechecker::TypeChecker;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let source_path = PathBuf::from(&manifest_dir)
        .join("../../resources/tetramesh_tetra_phase.tetra");
    println!("cargo:rerun-if-changed={}", source_path.display());

    let source = fs::read_to_string(&source_path).unwrap_or_else(|e| {
        panic!("failed to read {}: {e}", source_path.display())
    });

    let mut parser = Parser::new(&source);
    let program = parser.parse_program().unwrap_or_else(|errors| {
        panic!("Tetra-Lang parse failed for {}: {errors:?}", source_path.display())
    });

    let mut checker = TypeChecker::new();
    checker.check_program(&program).unwrap_or_else(|e| {
        panic!("Tetra-Lang typecheck failed for {}: {e:?}", source_path.display())
    });

    let mut generator = CodeGenerator::new();
    let generated = generator.generate(&program);

    let mut out = String::new();
    for line in generated.lines() {
        // Inner crate attributes are invalid inside an included module.
        if line.trim_start().starts_with("#![") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }

    out.push_str(
        r#"
// Public wrappers appended by tetramesh-core/build.rs.
pub fn tetra_phase_enter(to: u64) -> u64 {
    tm_phase_enter(to)
}

pub fn tetra_phase_current() -> u64 {
    tm_phase_current()
}

pub fn tetra_fold_scalar(value: f64, key: u64) -> u64 {
    tm_fold_scalar(value, key)
}

pub fn tetra_unfold_scalar(folded: u64, key: u64) -> f64 {
    tm_unfold_scalar(folded, key)
}

pub fn tetra_folded_observe(folded: u64) -> f64 {
    tm_folded_observe(folded)
}

pub fn tetra_phase_write(slot: u64, value: u64) -> u64 {
    tm_phase_write(slot, value)
}

pub fn tetra_phase_read(slot: u64) -> u64 {
    tm_phase_read(slot)
}

pub fn tetra_phase_has(slot: u64) -> u64 {
    tm_phase_has(slot)
}

pub fn tetra_phase_clear(slot: u64) -> u64 {
    tm_phase_clear(slot)
}

pub fn tetra_phase_reset() -> u64 {
    tm_phase_reset()
}

/// Apply a validated TetraMesh lifecycle transition through the generated
/// Tetra-Lang transition declarations. Returns 1 if the (from, to) pair is a
/// declared transition, 0 otherwise.
pub fn tetra_lifecycle_transition(from: u64, to: u64) -> u64 {
    match (from, to) {
        (0, 1) => { tm_idle_to_discovery_phase_0_to_phase_1(); 1 }
        (1, 2) => { tm_discovery_to_authentication_phase_1_to_phase_2(); 1 }
        (1, 0) => { tm_discovery_to_idle_phase_1_to_phase_0(); 1 }
        (2, 3) => { tm_authentication_to_capability_phase_2_to_phase_3(); 1 }
        (2, 0) => { tm_authentication_to_idle_phase_2_to_phase_0(); 1 }
        (3, 4) => { tm_capability_to_preparation_phase_3_to_phase_4(); 1 }
        (3, 0) => { tm_capability_to_idle_phase_3_to_phase_0(); 1 }
        (4, 5) => { tm_preparation_to_distribution_phase_4_to_phase_5(); 1 }
        (4, 0) => { tm_preparation_to_idle_phase_4_to_phase_0(); 1 }
        (5, 6) => { tm_distribution_to_execution_phase_5_to_phase_6(); 1 }
        (5, 9) => { tm_distribution_to_recovery_phase_5_to_phase_9(); 1 }
        (6, 7) => { tm_execution_to_verification_phase_6_to_phase_7(); 1 }
        (6, 9) => { tm_execution_to_recovery_phase_6_to_phase_9(); 1 }
        (7, 8) => { tm_verification_to_completion_phase_7_to_phase_8(); 1 }
        (7, 9) => { tm_verification_to_recovery_phase_7_to_phase_9(); 1 }
        (8, 0) => { tm_completion_to_idle_phase_8_to_phase_0(); 1 }
        (9, 5) => { tm_recovery_to_distribution_phase_9_to_phase_5(); 1 }
        (9, 0) => { tm_recovery_to_idle_phase_9_to_phase_0(); 1 }
        _ => 0,
    }
}

pub fn tetra_superpose_phase_sum(a: u64, b: u64, c: u64) -> u64 {
    tm_superpose_phase_sum(a, b, c)
}

pub fn tetra_superpose_phase_ids() -> u64 {
    tm_superpose_phase_ids()
}
"#,
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dest = out_dir.join("tetramesh_tetra_phase.rs");
    fs::write(&dest, out).unwrap_or_else(|e| {
        panic!("failed to write {}: {e}", dest.display())
    });
}
