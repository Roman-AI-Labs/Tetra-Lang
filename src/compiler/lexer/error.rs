//! Lexer error types for the Tetra language
//!
//! Defines error types that can occur during lexing, including position information.

use std::fmt;

/// Errors that can occur during lexing
#[derive(Debug, Clone, PartialEq)]
pub enum LexError {
    /// Unexpected character encountered
    UnexpectedChar {
        ch: char,
        line: usize,
        column: usize,
    },
    
    /// Invalid number format
    InvalidNumber {
        text: String,
        line: usize,
        column: usize,
    },
    
    /// Unterminated string literal
    UnterminatedString {
        line: usize,
        column: usize,
    },
    
    /// Unterminated character literal
    UnterminatedChar {
        line: usize,
        column: usize,
    },
    
    /// Invalid escape sequence in string
    InvalidEscapeSequence {
        sequence: String,
        line: usize,
        column: usize,
    },
    
    /// Invalid phase annotation format
    InvalidPhaseAnnotation {
        text: String,
        line: usize,
        column: usize,
    },
    
    /// Unexpected EOF
    UnexpectedEOF {
        expected: String,
        line: usize,
        column: usize,
    },
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use LexError::*;
        match self {
            UnexpectedChar { ch, line, column } => {
                write!(f, "Unexpected character '{}' at line {}, column {}", ch, line, column)
            }
            InvalidNumber { text, line, column } => {
                write!(f, "Invalid number '{}' at line {}, column {}", text, line, column)
            }
            UnterminatedString { line, column } => {
                write!(f, "Unterminated string at line {}, column {}", line, column)
            }
            UnterminatedChar { line, column } => {
                write!(f, "Unterminated character literal at line {}, column {}", line, column)
            }
            InvalidEscapeSequence { sequence, line, column } => {
                write!(f, "Invalid escape sequence '{}' at line {}, column {}", sequence, line, column)
            }
            InvalidPhaseAnnotation { text, line, column } => {
                write!(f, "Invalid phase annotation '{}' at line {}, column {}", text, line, column)
            }
            UnexpectedEOF { expected, line, column } => {
                write!(f, "Unexpected end of file, expected {} at line {}, column {}", expected, line, column)
            }
        }
    }
}

impl std::error::Error for LexError {}