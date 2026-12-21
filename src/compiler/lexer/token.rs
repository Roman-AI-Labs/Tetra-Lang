//! Token definitions for the Tetra lexer
//!
//! Defines all token types recognized by the Tetra lexer, including standard
//! programming language tokens and Tetra-specific 4D syntax elements.

use std::fmt;

/// Position of a token in the source code
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}

impl Span {
    pub fn new(line: usize, column: usize, offset: usize) -> Self {
        Self { line, column, offset }
    }
}

/// A token with its position in the source code
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

/// All token types recognized by the Tetra lexer
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Standard tokens
    Identifier(String),
    Integer(u64),
    Float(f64),
    String(String),
    Char(char),
    
    // Keywords
    KwModule,
    KwImport,
    KwFn,
    KwStruct,
    KwEnum,
    KwImpl,
    KwLet,
    KwMut,
    KwConst,
    KwIf,
    KwElse,
    KwMatch,
    KwLoop,
    KwWhile,
    KwFor,
    KwBreak,
    KwContinue,
    KwReturn,
    KwTrue,
    KwFalse,
    KwPub,
    KwUse,
    KwTransition,
    KwSuperpose,
    KwPhase,
    KwRequires,
    KwJump,
    
    // Symbols
    Plus,           // +
    Minus,          // -
    Star,           // *
    Slash,          // /
    Percent,        // %
    Caret,          // ^
    Ampersand,      // &
    Pipe,           // |
    Tilde,          // ~
    Bang,           // !
    Equal,          // =
    Lt,             // <
    Gt,             // >
    Dot,            // .
    Comma,          // ,
    Colon,          // :
    Semi,           // ;
    Hash,           // #
    Dollar,         // $
    At,             // @
    Question,       // ?
    
    // Delimiters
    LParen,         // (
    RParen,         // )
    LBrace,         // {
    RBrace,         // }
    LBracket,       // [
    RBracket,       // ]
    
    // Compound symbols
    PlusEqual,      // +=
    MinusEqual,     // -=
    StarEqual,      // *=
    SlashEqual,    // /=
    PercentEqual,  // %=
    EqualEqual,     // ==
    BangEqual,     // !=
    LtEqual,       // <=
    GtEqual,       // >=
    AmpAmp,        // &&
    PipePipe,      // ||
    LtLt,          // <<
    GtGt,          // >>
    Arrow,         // ->
    FatArrow,      // =>
    ColonColon,    // ::
    AtAt,          // @@
    
    // Tetra-specific tokens
    PhaseAnnotation(u32),        // @Phase(0)
    PhaseRange(u32, u32),        // @Phase(0..2)
    TransitionArrow,             // ->
    SuperposeKw,                 // superpose
    FoldKw,                      // fold
    UnfoldKw,                    // unfold
    StructAtPhase(u32),          // struct@Phase(0)
    
    // Special tokens
    Whitespace,
    Newline,
    Comment,
   _EOF,            // End of file
    _Error(String), // Error token
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use TokenKind::*;
        match self {
            // Standard tokens
            Identifier(name) => write!(f, "{}", name),
            Integer(val) => write!(f, "{}", val),
            Float(val) => write!(f, "{}", val),
            String(val) => write!(f, "\"{}\"", val),
            Char(val) => write!(f, "'{}'", val),
            
            // Keywords
            KwModule => write!(f, "module"),
            KwImport => write!(f, "import"),
            KwFn => write!(f, "fn"),
            KwStruct => write!(f, "struct"),
            KwEnum => write!(f, "enum"),
            KwImpl => write!(f, "impl"),
            KwLet => write!(f, "let"),
            KwMut => write!(f, "mut"),
            KwConst => write!(f, "const"),
            KwIf => write!(f, "if"),
            KwElse => write!(f, "else"),
            KwMatch => write!(f, "match"),
            KwLoop => write!(f, "loop"),
            KwWhile => write!(f, "while"),
            KwFor => write!(f, "for"),
            KwBreak => write!(f, "break"),
            KwContinue => write!(f, "continue"),
            KwReturn => write!(f, "return"),
            KwTrue => write!(f, "true"),
            KwFalse => write!(f, "false"),
            KwPub => write!(f, "pub"),
            KwUse => write!(f, "use"),
            KwTransition => write!(f, "transition"),
            KwSuperpose => write!(f, "superpose"),
            KwPhase => write!(f, "Phase"),
            KwRequires => write!(f, "requires"),
            KwJump => write!(f, "jump"),
            
            // Symbols
            Plus => write!(f, "+"),
            Minus => write!(f, "-"),
            Star => write!(f, "*"),
            Slash => write!(f, "/"),
            Percent => write!(f, "%"),
            Caret => write!(f, "^"),
            Ampersand => write!(f, "&"),
            Pipe => write!(f, "|"),
            Tilde => write!(f, "~"),
            Bang => write!(f, "!"),
            Equal => write!(f, "="),
            Lt => write!(f, "<"),
            Gt => write!(f, ">"),
            Dot => write!(f, "."),
            Comma => write!(f, ","),
            Colon => write!(f, ":"),
            Semi => write!(f, ";"),
            Hash => write!(f, "#"),
            Dollar => write!(f, "$"),
            At => write!(f, "@"),
            Question => write!(f, "?"),
            
            // Delimiters
            LParen => write!(f, "("),
            RParen => write!(f, ")"),
            LBrace => write!(f, "{{"),
            RBrace => write!(f, "}}"),
            LBracket => write!(f, "["),
            RBracket => write!(f, "]"),
            
            // Compound symbols
            PlusEqual => write!(f, "+="),
            MinusEqual => write!(f, "-="),
            StarEqual => write!(f, "*="),
            SlashEqual => write!(f, "/="),
            PercentEqual => write!(f, "%="),
            EqualEqual => write!(f, "=="),
            BangEqual => write!(f, "!="),
            LtEqual => write!(f, "<="),
            GtEqual => write!(f, ">="),
            AmpAmp => write!(f, "&&"),
            PipePipe => write!(f, "||"),
            LtLt => write!(f, "<<"),
            GtGt => write!(f, ">>"),
            Arrow => write!(f, "->"),
            FatArrow => write!(f, "=>"),
            ColonColon => write!(f, "::"),
            AtAt => write!(f, "@@"),
            
            // Tetra-specific tokens
            PhaseAnnotation(n) => write!(f, "@Phase({})", n),
            PhaseRange(start, end) => write!(f, "@Phase({}..{})", start, end),
            TransitionArrow => write!(f, "->"),
            SuperposeKw => write!(f, "superpose"),
            FoldKw => write!(f, "fold"),
            UnfoldKw => write!(f, "unfold"),
            StructAtPhase(n) => write!(f, "struct@Phase({})", n),
            
            // Special tokens
            Whitespace => write!(f, "whitespace"),
            Newline => write!(f, "newline"),
            Comment => write!(f, "comment"),
            _EOF => write!(f, "EOF"),
            _Error(msg) => write!(f, "ERROR: {}", msg),
        }
    }
}