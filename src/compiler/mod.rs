//! Tetra Compiler Modules

pub mod lexer;
pub mod parser;
pub mod typechecker;
pub mod codegen;
pub mod optimizer;
pub mod performance;

pub use lexer::Lexer;
