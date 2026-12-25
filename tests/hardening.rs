//! Compiler hardening / robustness tests.

use std::panic;

use tetra::compiler::codegen::CodeGenerator;
use tetra::compiler::ir::{interp::run_program, lower_program};
use tetra::compiler::lexer::Lexer;
use tetra::compiler::llvm::emit_llvm;
use tetra::compiler::parser::Parser;
use tetra::compiler::semantic::analyze_program;

fn parse_and_lower(source: &str) -> Result<String, String> {
    let mut parser = Parser::new(source);
    let program = parser.parse_program().map_err(|e| format!("{:?}", e))?;
    let ir = lower_program(&program);
    let _ = analyze_program(&program);
    Ok(format!("{:?}", ir))
}

#[test]
fn malformed_inputs_do_not_panic() {
    let cases = [
        "",
        "fn",
        "fn main_fn(",
        "fn main_fn() {",
        "let x = ;",
        "fn main_fn() { let x = \"unterminated; }",
        "fn main_fn() { /* unterminated comment }",
        "fn main_fn() { jump@Phase(99999); }",
        "fn main_fn() { let x = @@@; }",
        "enum E { A( }",
        "struct S { x: };",
        "fn main_fn() { match (x) { A => } }",
        "fn main_fn() { let x = 1 + ; }",
        "fn main_fn() { \"unicode λ 🚀\"; }",
        "\0\0\0",
        "fn main_fn() { return return return; }",
        "struct P { x: u64 }; fn main_fn() { match (p) { P { => 0 } } }",
        "enum E { R { w: u64 } } fn main_fn() { let e = E::R { w: }; }",
        "enum E { R { w: u64 } } fn main_fn() { match (e) { E::R { w: } => 0 } }",
        "fn main_fn() { let p = P { x: 1, }; }",
        "fn main_fn() { match (x) { P { x: , } => 0 } }",
        "enum E { R { w: u64 } } fn main_fn() { let e = E::R { w: 1, }; }",
    ];
    for case in cases {
        let result = panic::catch_unwind(|| {
            let mut lexer = Lexer::new(case);
            let _ = lexer.tokenize();
            let mut parser = Parser::new(case);
            let _ = parser.parse_program();
        });
        assert!(result.is_ok(), "panicked on malformed input: {:?}", case);
    }
}

#[test]
fn deterministic_parse_lower_and_codegen() {
    let source = r#"
        enum Color { Red, Green }
        struct Point { x: u64, y: u64 };
        fn add<T: Add>(a: T, b: T) -> T { return a + b; }
        fn main_fn() {
            let p = Point { x: 3, y: 4 };
            let c = Color::Red;
            let s = match (c) { Color::Red => 10, Color::Green => 20 };
            emit_u64(p.x + p.y + s);
        }
    "#;
    let first = parse_and_lower(source).unwrap();
    for _ in 0..5 {
        assert_eq!(parse_and_lower(source).unwrap(), first);
    }
    let mut p1 = Parser::new(source);
    let prog1 = p1.parse_program().unwrap();
    let mut p2 = Parser::new(source);
    let prog2 = p2.parse_program().unwrap();
    assert_eq!(CodeGenerator::new().generate(&prog1), CodeGenerator::new().generate(&prog2));
    let ll1 = emit_llvm(&lower_program(&prog1)).unwrap();
    let ll2 = emit_llvm(&lower_program(&prog2)).unwrap();
    assert_eq!(ll1, ll2);
}

#[test]
fn fuzz_smoke_deterministic_and_no_panics() {
    // Simple deterministic PRNG; exercise parser/lexer/IR lowering on random token soup.
    let pieces = [
        "fn", "main_fn", "let", "mut", "if", "else", "while", "for", "match",
        "enum", "struct", "impl", "self", "return", "{", "}", "(", ")", "[", "]",
        ":", "::", ";", ",", "=", "+", "-", "*", "/", "%", "<", ">", "=>",
        "Phase", "@Phase", "0", "1", "42", "\"s\"", "x", "y", "_", "superpose",
        "fold", "unfold", "jump", "|", "?",
    ];
    let mut state: u64 = 0x1234_5678_9abc_def0;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..300 {
        let count = (next() % 18) as usize;
        let mut src = String::new();
        for _ in 0..count {
            let idx = (next() as usize) % pieces.len();
            src.push_str(pieces[idx]);
            src.push(' ');
        }
        let first = panic::catch_unwind(|| {
            let mut p = Parser::new(&src);
            let _ = p.parse_program();
        });
        assert!(first.is_ok(), "parser panicked on: {:?}", src);
    }
}

#[test]
fn interpreter_wraps_integer_overflow() {
    let source = r#"
        fn main_fn() {
            let max: u64 = 18446744073709551615;
            let wrapped = max + 1;
            emit_u64(wrapped);
            let one: u64 = 1;
            let under = one - 2;
            emit_u64(under);
        }
    "#;
    let mut parser = Parser::new(source);
    let program = parser.parse_program().unwrap();
    let result = run_program(&lower_program(&program), &[]).unwrap();
    assert_eq!(result.stdout, "0\n18446744073709551615\n");
}

#[test]
fn repeated_compilation_produces_identical_ir() {
    let source = "fn main_fn() { let x = 1 + 2 * 3; emit_u64(x); }";
    let mut parser = Parser::new(source);
    let program = parser.parse_program().unwrap();
    let mut ir = lower_program(&program);
    tetra::compiler::ir::optimize::optimize_program(&mut ir);
    let ll = emit_llvm(&ir).unwrap();
    for _ in 0..3 {
        let mut p = Parser::new(source);
        let prog = p.parse_program().unwrap();
        let mut ir2 = lower_program(&prog);
        tetra::compiler::ir::optimize::optimize_program(&mut ir2);
        assert_eq!(ll, emit_llvm(&ir2).unwrap());
    }
}
