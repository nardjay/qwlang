use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorCategory {
    Lex,
    Parse,
    Semantic,
    Codegen,
    Io,
}

impl fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorCategory::Lex => write!(f, "Syntax Error (Lexer)"),
            ErrorCategory::Parse => write!(f, "Syntax Error (Parser)"),
            ErrorCategory::Semantic => write!(f, "Semantic Error"),
            ErrorCategory::Codegen => write!(f, "Codegen Error"),
            ErrorCategory::Io => write!(f, "I/O Error"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QwError {
    pub category: ErrorCategory,
    pub message: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
}

impl QwError {
    pub fn new(
        category: ErrorCategory,
        message: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        column: usize,
    ) -> Self {
        Self {
            category,
            message: message.into(),
            file: file.into(),
            line,
            column,
        }
    }
}

impl fmt::Display for QwError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "QW Error [{}]: {}\n  File: {}\n  Line: {}, Column: {}",
                self.category, self.message, self.file, self.line, self.column
            )
        } else {
            write!(
                f,
                "QW Error [{}]: {}\n  File: {}",
                self.category, self.message, self.file
            )
        }
    }
}

impl std::error::Error for QwError {}
