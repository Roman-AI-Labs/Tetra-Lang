//! Tetra Lexer Module
//!
//! This module handles tokenizing Tetra source code, including recognition of
//! phase annotations and 4D-specific syntax elements.

pub mod token;
pub mod lexer;
pub mod error;

pub use lexer::Lexer;
pub use token::Token;
pub use error::LexError;