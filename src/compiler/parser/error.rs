//! Parser error types for Tetra
//!
//! This module defines error types that can occur during parsing,
//! including syntax errors and unexpected token errors.

use crate::compiler::lexer::token::Span;
use std::fmt;

/// Errors that can occur during parsing
#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    /// Unexpected token encountered
    UnexpectedToken {
        expected: Vec<String>,
        found: String,
        span: Span,
    },
    
    /// General syntax error
    SyntaxError {
        message: String,
        span: Span,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ParseError::UnexpectedToken { expected, found, span } => {
                write!(f, "Unexpected token '{}' at line {}, column {}. Expected one of: {}",
                       found, span.line, span.column, expected.join(", "))
            },
            ParseError::SyntaxError { message, span } => {
                write!(f, "Syntax error at line {}, column {}: {}",
                       span.line, span.column, message)
            },
        }
    }
}

impl std::error::Error for ParseError {}

impl ParseError {
    /// Get the span where the error occurred
    pub fn span(&self) -> &Span {
        match self {
            ParseError::UnexpectedToken { span, .. } => span,
            ParseError::SyntaxError { span, .. } => span,
        }
    }
}