#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}

impl Span {
    pub fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    Say,
    Var,
    Const,
    If,
    Else,
    End,
    While,
    Repeat,
    For,
    In,
    Break,
    Continue,
    Fn,
    Return,
    Import,
    Struct,
    Enum,
    Match,
    Case,
    Spawn,
    Try,
    Catch,
    Throw,
    True,
    False,
    Null,
    And,
    Or,
    Not,

    // Identifiers and Literals
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),

    // Arithmetic Operators
    Plus,
    Minus,
    Star,
    Slash,
    SlashSlash,
    Percent,

    // Assignment Operators
    Equal,
    PlusEqual,
    MinusEqual,
    StarEqual,
    SlashEqual,

    // Comparison Operators
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,

    // Delimiters & Type Annotations
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Colon,
    Arrow,

    // Control
    Newline,
    Eof,
}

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
