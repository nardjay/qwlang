use crate::error::{ErrorCategory, QwError};
use crate::token::{Span, Token, TokenKind};

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    column: usize,
    file: String,
}

impl Lexer {
    pub fn new(source: &str, file: impl Into<String>) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            column: 1,
            file: file.into(),
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, QwError> {
        let mut tokens = Vec::new();

        while !self.is_at_end() {
            let ch = self.peek();

            if ch == ' ' || ch == '\t' || ch == '\r' {
                self.advance();
                continue;
            }

            if ch == '\n' {
                let span = self.span();
                self.advance();
                if !matches!(tokens.last().map(|t: &Token| &t.kind), Some(TokenKind::Newline) | None) {
                    tokens.push(Token::new(TokenKind::Newline, span));
                }
                continue;
            }

            if ch == '#' {
                while !self.is_at_end() && self.peek() != '\n' {
                    self.advance();
                }
                continue;
            }

            if ch == '"' || ch == '\'' || ch == '`' {
                tokens.push(self.lex_string(ch)?);
                continue;
            }

            if ch.is_ascii_digit() {
                tokens.push(self.lex_number()?);
                continue;
            }

            if ch.is_ascii_alphabetic() || ch == '_' {
                let tok = self.lex_identifier();
                if matches!(&tok.kind, TokenKind::Ident(w) if w == "elsif") {
                    // 'elsif' is an alias for 'else if'
                    tokens.push(Token::new(TokenKind::Else, tok.span));
                    tokens.push(Token::new(TokenKind::If, tok.span));
                } else {
                    tokens.push(tok);
                }
                continue;
            }

            let span = self.span();
            let token = match ch {
                '(' => {
                    self.advance();
                    Token::new(TokenKind::LParen, span)
                }
                ')' => {
                    self.advance();
                    Token::new(TokenKind::RParen, span)
                }
                '[' => {
                    self.advance();
                    Token::new(TokenKind::LBracket, span)
                }
                ']' => {
                    self.advance();
                    Token::new(TokenKind::RBracket, span)
                }
                '{' => {
                    self.advance();
                    Token::new(TokenKind::LBrace, span)
                }
                '}' => {
                    self.advance();
                    Token::new(TokenKind::RBrace, span)
                }
                ',' => {
                    self.advance();
                    Token::new(TokenKind::Comma, span)
                }
                '.' => {
                    self.advance();
                    if self.match_char('.') {
                        if self.match_char('=') {
                            Token::new(TokenKind::DotDotEq, span)
                        } else {
                            Token::new(TokenKind::DotDot, span)
                        }
                    } else {
                        Token::new(TokenKind::Dot, span)
                    }
                }
                ':' => {
                    self.advance();
                    Token::new(TokenKind::Colon, span)
                }
                '%' => {
                    self.advance();
                    Token::new(TokenKind::Percent, span)
                }
                '+' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::PlusEqual, span)
                    } else {
                        Token::new(TokenKind::Plus, span)
                    }
                }
                '-' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::MinusEqual, span)
                    } else if self.match_char('>') {
                        Token::new(TokenKind::Arrow, span)
                    } else {
                        Token::new(TokenKind::Minus, span)
                    }
                }
                '*' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::StarEqual, span)
                    } else {
                        Token::new(TokenKind::Star, span)
                    }
                }
                '/' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::SlashEqual, span)
                    } else if self.match_char('/') {
                        Token::new(TokenKind::SlashSlash, span)
                    } else {
                        Token::new(TokenKind::Slash, span)
                    }
                }
                '=' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::EqualEqual, span)
                    } else {
                        Token::new(TokenKind::Equal, span)
                    }
                }
                '!' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::BangEqual, span)
                    } else {
                        return Err(QwError::new(
                            ErrorCategory::Lex,
                            "Unexpected character '!'. Use 'not' for logical negation or '!=' for inequality.",
                            &self.file,
                            span.line,
                            span.column,
                        ));
                    }
                }
                '<' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::LessEqual, span)
                    } else {
                        Token::new(TokenKind::Less, span)
                    }
                }
                '>' => {
                    self.advance();
                    if self.match_char('=') {
                        Token::new(TokenKind::GreaterEqual, span)
                    } else {
                        Token::new(TokenKind::Greater, span)
                    }
                }
                other => {
                    return Err(QwError::new(
                        ErrorCategory::Lex,
                        format!("Unexpected character '{}'", other),
                        &self.file,
                        span.line,
                        span.column,
                    ));
                }
            };

            tokens.push(token);
        }

        tokens.push(Token::new(TokenKind::Eof, self.span()));
        Ok(tokens)
    }

    fn lex_string(&mut self, delimiter: char) -> Result<Token, QwError> {
        let start_span = self.span();
        self.advance();
        let mut value = String::new();

        while !self.is_at_end() {
            let ch = self.peek();
            if ch == '{' {
                if let Some(n) = self.interp_span_len() {
                    for _ in 0..n {
                        value.push(self.advance());
                    }
                    continue;
                }
            }
            if ch == delimiter {
                self.advance();
                return Ok(Token::new(TokenKind::Str(value), start_span));
            }
            if ch == '\n' {
                return Err(QwError::new(
                    ErrorCategory::Lex,
                    format!("Unterminated string literal (expected closing {})", delimiter),
                    &self.file,
                    start_span.line,
                    start_span.column,
                ));
            }
            if ch == '\\' {
                self.advance();
                if self.is_at_end() {
                    return Err(QwError::new(
                        ErrorCategory::Lex,
                        "Unterminated escape sequence in string literal",
                        &self.file,
                        start_span.line,
                        start_span.column,
                    ));
                }
                let esc = self.advance();
                match esc {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    '\\' => value.push('\\'),
                    '"' => value.push('"'),
                    '\'' => value.push('\''),
                    '`' => value.push('`'),
                    other => {
                        value.push('\\');
                        value.push(other);
                    }
                }
            } else {
                value.push(self.advance());
            }
        }

        Err(QwError::new(
            ErrorCategory::Lex,
            format!("Unterminated string literal (expected closing {})", delimiter),
            &self.file,
            start_span.line,
            start_span.column,
        ))
    }

    fn lex_number(&mut self) -> Result<Token, QwError> {
        let start_span = self.span();
        let mut num_str = String::new();
        let mut is_float = false;

        while !self.is_at_end() && self.peek().is_ascii_digit() {
            num_str.push(self.advance());
        }

        if !self.is_at_end()
            && self.peek() == '.'
            && self.peek_next().is_some_and(|c| c.is_ascii_digit())
        {
            is_float = true;
            num_str.push(self.advance());
            while !self.is_at_end() && self.peek().is_ascii_digit() {
                num_str.push(self.advance());
            }
        }

        if is_float {
            let val: f64 = num_str.parse().map_err(|_| {
                QwError::new(
                    ErrorCategory::Lex,
                    format!("Invalid decimal literal '{}'", num_str),
                    &self.file,
                    start_span.line,
                    start_span.column,
                )
            })?;
            Ok(Token::new(TokenKind::Float(val), start_span))
        } else {
            let val: i64 = num_str.parse().map_err(|_| {
                QwError::new(
                    ErrorCategory::Lex,
                    format!("Invalid integer literal '{}'", num_str),
                    &self.file,
                    start_span.line,
                    start_span.column,
                )
            })?;
            Ok(Token::new(TokenKind::Int(val), start_span))
        }
    }

    fn lex_identifier(&mut self) -> Token {
        let start_span = self.span();
        let mut ident = String::new();

        while !self.is_at_end() && (self.peek().is_ascii_alphanumeric() || self.peek() == '_') {
            ident.push(self.advance());
        }

        let kind = match ident.as_str() {
            "say" => TokenKind::Say,
            "var" => TokenKind::Var,
            "const" => TokenKind::Const,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "end" => TokenKind::End,
            "while" => TokenKind::While,
            "repeat" => TokenKind::Repeat,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "fn" => TokenKind::Fn,
            "return" => TokenKind::Return,
            "import" => TokenKind::Import,
            "struct" => TokenKind::Struct,
            "enum" => TokenKind::Enum,
            "match" => TokenKind::Match,
            "case" => TokenKind::Case,
            "spawn" => TokenKind::Spawn,
            "try" => TokenKind::Try,
            "catch" => TokenKind::Catch,
            "throw" => TokenKind::Throw,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "null" => TokenKind::Null,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            _ => TokenKind::Ident(ident),
        };

        Token::new(kind, start_span)
    }

    /// Length of a `{...}` interpolation span starting at `self.pos` (on the same line),
    /// where quotes inside the braces belong to nested string literals. None if unmatched.
    fn interp_span_len(&self) -> Option<usize> {
        let mut j = self.pos + 1;
        let mut depth = 1usize;
        let mut nested: Option<char> = None;
        let mut escaped = false;
        while j < self.chars.len() {
            let c = self.chars[j];
            if c == '\n' {
                return None;
            }
            if let Some(q) = nested {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    nested = None;
                }
            } else if c == '"' || c == '\'' || c == '`' {
                nested = Some(c);
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return Some(j + 1 - self.pos);
                }
            }
            j += 1;
        }
        None
    }

    fn is_at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> char {
        self.chars[self.pos]
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> char {
        let ch = self.chars[self.pos];
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        ch
    }

    fn match_char(&mut self, expected: char) -> bool {
        if !self.is_at_end() && self.peek() == expected {
            self.advance();
            true
        } else {
            false
        }
    }

    fn span(&self) -> Span {
        Span::new(self.line, self.column)
    }
}
