//! Tetra Compiler Modules

pub mod lexer;
pub mod parser;
pub mod typechecker;
pub mod codegen;
pub mod optimizer;
pub mod performance;
pub mod diagnostics;
pub mod semantic;
pub mod lint;
pub mod modules;
pub mod ir;
pub mod llvm;

pub use lexer::Lexer;
