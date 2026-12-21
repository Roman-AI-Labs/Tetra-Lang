//! Main lexer implementation for the Tetra language
//!
//! Converts Tetra source code into a stream of tokens, recognizing both standard
//! programming language syntax and Tetra-specific 4D constructs.

use crate::compiler::lexer::{
    token::{Token, TokenKind, Span},
    error::LexError,
};

/// Lexer for Tetra source code
pub struct Lexer {
    input: Vec<char>,
    position: usize,
    read_position: usize,
    ch: char,
    line: usize,
    column: usize,
}

impl Lexer {
    /// Create a new lexer from source text
    pub fn new(input: &str) -> Self {
        let chars: Vec<char> = input.chars().collect();
        let mut lexer = Self {
            input: chars,
            position: 0,
            read_position: 0,
            ch: '\0',
            line: 1,
            column: 0,
        };
        lexer.read_char();
        lexer
    }
    
    /// Read the next character from input
    fn read_char(&mut self) {
        if self.read_position >= self.input.len() {
            self.ch = '\0';
        } else {
            self.ch = self.input[self.read_position];
        }
        
        if self.ch == '\n' {
            self.line += 1;
            self.column = 0;
        } else {
            self.column += 1;
        }
        
        self.position = self.read_position;
        self.read_position += 1;
    }
    
    /// Get the current position as a Span
    fn current_span(&self) -> Span {
        Span::new(self.line, self.column, self.position)
    }
    
    /// Peek at the next character without consuming it
    fn peek_char(&self) -> char {
        if self.read_position >= self.input.len() {
            '\0'
        } else {
            self.input[self.read_position]
        }
    }
    
    /// Skip whitespace characters
    fn skip_whitespace(&mut self) {
        while self.ch.is_whitespace() && self.ch != '\0' {
            self.read_char();
        }
    }
    
    /// Read an identifier or keyword
    fn read_identifier(&mut self) -> String {
        let start_position = self.position;
        while self.ch.is_alphabetic() || self.ch.is_numeric() || self.ch == '_' {
            self.read_char();
        }
        self.input[start_position..self.position].iter().collect()
    }
    
    /// Read a number (integer or float)
    fn read_number(&mut self) -> Result<String, LexError> {
        let start_position = self.position;
        
        // Read integer part
        while self.ch.is_numeric() {
            self.read_char();
        }
        
        // Check for decimal point
        if self.ch == '.' && self.peek_char().is_numeric() {
            self.read_char(); // consume '.'
            while self.ch.is_numeric() {
                self.read_char();
            }
        }
        
        Ok(self.input[start_position..self.position].iter().collect())
    }
    
    /// Read a string literal
    fn read_string(&mut self) -> Result<String, LexError> {
        let start_line = self.line;
        let start_column = self.column;
        self.read_char(); // consume opening quote
        
        let start_position = self.position;
        while self.ch != '"' && self.ch != '\0' {
            if self.ch == '\\' {
                self.read_char(); // consume escape character
            }
            self.read_char();
        }
        
        if self.ch == '\0' {
            return Err(LexError::UnterminatedString {
                line: start_line,
                column: start_column,
            });
        }
        
        let result: String = self.input[start_position..self.position].iter().collect();
        self.read_char(); // consume closing quote
        Ok(result)
    }
    
    /// Read a character literal
    fn read_char_literal(&mut self) -> Result<char, LexError> {
        let start_line = self.line;
        let start_column = self.column;
        self.read_char(); // consume opening quote
        
        let ch = if self.ch == '\\' {
            self.read_char(); // consume escape character
            match self.ch {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '\\' => '\\',
                '\'' => '\'',
                '"' => '"',
                _ => {
                    return Err(LexError::InvalidEscapeSequence {
                        sequence: format!("\\{}", self.ch),
                        line: self.line,
                        column: self.column,
                    });
                }
            }
        } else {
            self.ch
        };
        
        self.read_char(); // consume character
        
        if self.ch != '\'' {
            return Err(LexError::UnterminatedChar {
                line: start_line,
                column: start_column,
            });
        }
        
        self.read_char(); // consume closing quote
        Ok(ch)
    }
    
    /// Read a phase annotation like @Phase(0)
    fn read_phase_annotation(&mut self) -> Result<TokenKind, LexError> {
        let start_line = self.line;
        let start_column = self.column;
        
        // We've already consumed '@'
        if self.ch != 'P' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: "@".to_string(),
                line: start_line,
                column: start_column,
            });
        }
        
        // Read "Phase"
        let mut ident = String::from("@");
        while self.ch.is_alphabetic() && self.ch != '(' {
            ident.push(self.ch);
            self.read_char();
        }
        
        if ident != "@Phase" {
            return Err(LexError::InvalidPhaseAnnotation {
                text: ident,
                line: start_line,
                column: start_column,
            });
        }
        
        // Expect opening parenthesis
        if self.ch != '(' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: ident,
                line: start_line,
                column: start_column,
            });
        }
        
        self.read_char(); // consume '('
        
        // Read phase number
        let start_pos = self.position;
        while self.ch.is_numeric() {
            self.read_char();
        }
        
        let num_str: String = self.input[start_pos..self.position].iter().collect();
        let phase_num = num_str.parse::<u32>().map_err(|_| LexError::InvalidPhaseAnnotation {
            text: format!("@Phase({}", num_str),
            line: start_line,
            column: start_column,
        })?;
        
        // Check for range
        if self.ch == '.' && self.peek_char() == '.' {
            self.read_char(); // consume first '.'
            self.read_char(); // consume second '.'
            
            // Read end number
            let start_pos = self.position;
            while self.ch.is_numeric() {
                self.read_char();
            }
            
            let end_str: String = self.input[start_pos..self.position].iter().collect();
            let end_num = end_str.parse::<u32>().map_err(|_| LexError::InvalidPhaseAnnotation {
                text: format!("@Phase({}..{}", phase_num, end_str),
                line: start_line,
                column: start_column,
            })?;
            
            // Expect closing parenthesis
            if self.ch != ')' {
                return Err(LexError::InvalidPhaseAnnotation {
                    text: format!("@Phase({}..{})", phase_num, end_num),
                    line: start_line,
                    column: start_column,
                });
            }
            
            self.read_char(); // consume ')'
            return Ok(TokenKind::PhaseRange(phase_num, end_num));
        }
        
        // Expect closing parenthesis
        if self.ch != ')' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: format!("@Phase({}", num_str),
                line: start_line,
                column: start_column,
            });
        }
        
        self.read_char(); // consume ')'
        Ok(TokenKind::PhaseAnnotation(phase_num))
    }
    
    /// Read a struct@Phase(0) annotation
    fn read_struct_at_phase(&mut self) -> Result<TokenKind, LexError> {
        let start_line = self.line;
        let start_column = self.column;
        
        // We've already consumed 'struct@'
        if self.ch != 'P' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: "struct@".to_string(),
                line: start_line,
                column: start_column,
            });
        }
        
        // Read "Phase"
        let mut ident = String::from("struct@");
        while self.ch.is_alphabetic() && self.ch != '(' {
            ident.push(self.ch);
            self.read_char();
        }
        
        if ident != "struct@Phase" {
            return Err(LexError::InvalidPhaseAnnotation {
                text: ident,
                line: start_line,
                column: start_column,
            });
        }
        
        // Expect opening parenthesis
        if self.ch != '(' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: ident,
                line: start_line,
                column: start_column,
            });
        }
        
        self.read_char(); // consume '('
        
        // Read phase number
        let start_pos = self.position;
        while self.ch.is_numeric() {
            self.read_char();
        }
        
        let num_str: String = self.input[start_pos..self.position].iter().collect();
        let phase_num = num_str.parse::<u32>().map_err(|_| LexError::InvalidPhaseAnnotation {
            text: format!("struct@Phase({}", num_str),
            line: start_line,
            column: start_column,
        })?;
        
        // Expect closing parenthesis
        if self.ch != ')' {
            return Err(LexError::InvalidPhaseAnnotation {
                text: format!("struct@Phase({}", num_str),
                line: start_line,
                column: start_column,
            });
        }
        
        self.read_char(); // consume ')'
        Ok(TokenKind::StructAtPhase(phase_num))
    }
    
    /// Convert an identifier to a keyword if it matches
    fn lookup_keyword(ident: &str) -> TokenKind {
        use TokenKind::*;
        match ident {
            "module" => KwModule,
            "import" => KwImport,
            "fn" => KwFn,
            "struct" => KwStruct,
            "enum" => KwEnum,
            "impl" => KwImpl,
            "let" => KwLet,
            "mut" => KwMut,
            "const" => KwConst,
            "if" => KwIf,
            "else" => KwElse,
            "match" => KwMatch,
            "loop" => KwLoop,
            "while" => KwWhile,
            "for" => KwFor,
            "break" => KwBreak,
            "continue" => KwContinue,
            "return" => KwReturn,
            "true" => KwTrue,
            "false" => KwFalse,
            "pub" => KwPub,
            "use" => KwUse,
            "transition" => KwTransition,
            "superpose" => SuperposeKw,
            "requires" => KwRequires,
            "jump" => KwJump,
            "fold" => FoldKw,
            "unfold" => UnfoldKw,
            _ => Identifier(ident.to_string()),
        }
    }
    
    /// Get the next token from the input
    pub fn next_token(&mut self) -> Result<Option<Token>, LexError> {
        self.skip_whitespace();
        
        let span = self.current_span();
        let token_kind = match self.ch {
            // Single character tokens
            '(' => { self.read_char(); TokenKind::LParen },
            ')' => { self.read_char(); TokenKind::RParen },
            '{' => { self.read_char(); TokenKind::LBrace },
            '}' => { self.read_char(); TokenKind::RBrace },
            '[' => { self.read_char(); TokenKind::LBracket },
            ']' => { self.read_char(); TokenKind::RBracket },
            ',' => { self.read_char(); TokenKind::Comma },
            ';' => { self.read_char(); TokenKind::Semi },
            ':' => {
                self.read_char();
                if self.ch == ':' {
                    self.read_char();
                    TokenKind::ColonColon
                } else {
                    TokenKind::Colon
                }
            },
            '.' => { self.read_char(); TokenKind::Dot },
            '?' => { self.read_char(); TokenKind::Question },
            '#' => { self.read_char(); TokenKind::Hash },
            '$' => { self.read_char(); TokenKind::Dollar },
            
            // Potentially multi-character tokens
            '=' => {
                self.read_char();
                if self.ch == '>' {
                    self.read_char();
                    TokenKind::FatArrow
                } else if self.ch == '=' {
                    self.read_char();
                    TokenKind::EqualEqual
                } else {
                    TokenKind::Equal
                }
            },
            '+' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::PlusEqual
                } else {
                    TokenKind::Plus
                }
            },
            '-' => {
                self.read_char();
                if self.ch == '>' {
                    self.read_char();
                    TokenKind::Arrow // Could be TransitionArrow depending on context
                } else if self.ch == '=' {
                    self.read_char();
                    TokenKind::MinusEqual
                } else {
                    TokenKind::Minus
                }
            },
            '*' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::StarEqual
                } else {
                    TokenKind::Star
                }
            },
            '/' => {
                self.read_char();
                if self.ch == '/' || self.ch == '*' {
                    // Comment
                    self.read_comment()?;
                    return self.next_token(); // Recursively get next token
                } else if self.ch == '=' {
                    self.read_char();
                    TokenKind::SlashEqual
                } else {
                    TokenKind::Slash
                }
            },
            '%' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::PercentEqual
                } else {
                    TokenKind::Percent
                }
            },
            '!' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::BangEqual
                } else {
                    TokenKind::Bang
                }
            },
            '<' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::LtEqual
                } else if self.ch == '<' {
                    self.read_char();
                    TokenKind::LtLt
                } else {
                    TokenKind::Lt
                }
            },
            '>' => {
                self.read_char();
                if self.ch == '=' {
                    self.read_char();
                    TokenKind::GtEqual
                } else if self.ch == '>' {
                    self.read_char();
                    TokenKind::GtGt
                } else {
                    TokenKind::Gt
                }
            },
            '&' => {
                self.read_char();
                if self.ch == '&' {
                    self.read_char();
                    TokenKind::AmpAmp
                } else {
                    TokenKind::Ampersand
                }
            },
            '|' => {
                self.read_char();
                if self.ch == '|' {
                    self.read_char();
                    TokenKind::PipePipe
                } else {
                    TokenKind::Pipe
                }
            },
            '"' => {
                let string_val = self.read_string()?;
                TokenKind::String(string_val)
            },
            '\'' => {
                let char_val = self.read_char_literal()?;
                TokenKind::Char(char_val)
            },
            '@' => {
                self.read_char();
                if self.ch == '@' {
                    self.read_char();
                    TokenKind::AtAt
                } else if self.ch == 'P' && 
                          self.peek_char() == 'h' && 
                          self.input.get(self.read_position + 1).copied().unwrap_or('\0') == 'a' {
                    // Check if it's @Phase
                    self.read_phase_annotation()?
                } else if self.ch == 'P' && 
                          self.peek_char() == 'h' && 
                          self.input.get(self.read_position + 1).copied().unwrap_or('\0') == 'a' {
                    // Check if it's @Phase (duplicate check for clarity)
                    self.read_phase_annotation()?
                } else {
                    TokenKind::At
                }
            },
            
            // End of file
            '\0' => {
                return Ok(None);
            },
            
            // Numbers
            ch if ch.is_numeric() => {
                let num_str = self.read_number()?;
                if num_str.contains('.') {
                    let float_val = num_str.parse::<f64>().map_err(|_| LexError::InvalidNumber {
                        text: num_str.clone(),
                        line: span.line,
                        column: span.column,
                    })?;
                    TokenKind::Float(float_val)
                } else {
                    let int_val = num_str.parse::<u64>().map_err(|_| LexError::InvalidNumber {
                        text: num_str.clone(),
                        line: span.line,
                        column: span.column,
                    })?;
                    TokenKind::Integer(int_val)
                }
            },
            
            // Identifiers and keywords
            ch if ch.is_alphabetic() || ch == '_' => {
                let ident = self.read_identifier();
                
                // Special case: struct@Phase(n)
                if ident == "struct" && self.ch == '@' {
                    self.read_char(); // consume '@'
                    self.read_struct_at_phase()?
                } else {
                    Self::lookup_keyword(&ident)
                }
            },
            
            // Unexpected character
            ch => {
                let error_ch = ch;
                self.read_char();
                return Err(LexError::UnexpectedChar {
                    ch: error_ch,
                    line: span.line,
                    column: span.column,
                });
            }
        };
        
        Ok(Some(Token::new(token_kind, span)))
    }
    
    /// Read a comment (either line or block)
    fn read_comment(&mut self) -> Result<(), LexError> {
        if self.ch == '/' {
            // Line comment
            while self.ch != '\n' && self.ch != '\0' {
                self.read_char();
            }
        } else if self.ch == '*' {
            // Block comment
            self.read_char(); // consume '*'
            loop {
                if self.ch == '*' && self.peek_char() == '/' {
                    self.read_char(); // consume '*'
                    self.read_char(); // consume '/'
                    break;
                }
                if self.ch == '\0' {
                    return Err(LexError::UnterminatedString {
                        line: self.line,
                        column: self.column,
                    });
                }
                self.read_char();
            }
        }
        Ok(())
    }
    
    /// Tokenize the entire input
    pub fn tokenize(&mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();
        while let Some(token) = self.next_token()? {
            tokens.push(token);
        }
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_simple_tokens() {
        let source = "let x = 5;";
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize().unwrap();
        
        assert_eq!(tokens.len(), 5);
        assert!(matches!(tokens[0].kind, TokenKind::KwLet));
        assert!(matches!(tokens[1].kind, TokenKind::Identifier(_)));
        assert!(matches!(tokens[2].kind, TokenKind::Equal));
        assert!(matches!(tokens[3].kind, TokenKind::Integer(5)));
        assert!(matches!(tokens[4].kind, TokenKind::Semi));
    }
    
    #[test]
    fn test_phase_annotation() {
        let source = "@Phase(0)";
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize().unwrap();
        
        assert_eq!(tokens.len(), 1);
        assert!(matches!(tokens[0].kind, TokenKind::PhaseAnnotation(0)));
    }
    
    #[test]
    fn test_struct_at_phase() {
        let source = "struct@Phase(1) MyStruct {}";
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize().unwrap();
        
        assert_eq!(tokens.len(), 4);
        assert!(matches!(tokens[0].kind, TokenKind::StructAtPhase(1)));
        assert!(matches!(tokens[1].kind, TokenKind::Identifier(_)));
        assert!(matches!(tokens[2].kind, TokenKind::LBrace));
        assert!(matches!(tokens[3].kind, TokenKind::RBrace));
    }
    
    #[test]
    fn test_percent_operator() {
        let source = "let x = 10 % 3;";
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize().unwrap();
        
        assert_eq!(tokens.len(), 7);
        assert!(matches!(tokens[0].kind, TokenKind::KwLet));
        assert!(matches!(tokens[1].kind, TokenKind::Identifier(_)));
        assert!(matches!(tokens[2].kind, TokenKind::Equal));
        assert!(matches!(tokens[3].kind, TokenKind::Integer(10)));
        assert!(matches!(tokens[4].kind, TokenKind::Percent));
        assert!(matches!(tokens[5].kind, TokenKind::Integer(3)));
        assert!(matches!(tokens[6].kind, TokenKind::Semi));
    }
    
    #[test]
    fn test_percent_equal_operator() {
        let source = "x %= 3;";
        let mut lexer = Lexer::new(source);
        let tokens = lexer.tokenize().unwrap();
        
        assert_eq!(tokens.len(), 4);
        assert!(matches!(tokens[0].kind, TokenKind::Identifier(_)));
        assert!(matches!(tokens[1].kind, TokenKind::PercentEqual));
        assert!(matches!(tokens[2].kind, TokenKind::Integer(3)));
        assert!(matches!(tokens[3].kind, TokenKind::Semi));
    }
}