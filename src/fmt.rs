#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Normal,
    Match,
    Case,
    /// `enum` body: every line is a variant name, never a block opener.
    Enum,
}

pub fn format_qw(source: &str) -> String {
    let mut out = String::new();
    let mut stack: Vec<BlockKind> = Vec::new();

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out.push('\n');
            continue;
        }

        let first_word = trimmed.split_whitespace().next().unwrap_or("");
        // `end)` closes a closure argument, e.g. `fn(x: int) ... end)`.
        let word = first_word.trim_end_matches(')');
        let in_enum = matches!(stack.last(), Some(BlockKind::Enum));

        if word == "end" {
            if matches!(stack.last(), Some(BlockKind::Case)) {
                stack.pop();
            }
            if !stack.is_empty() {
                stack.pop();
            }
        } else if !in_enum {
            match word {
                "else" | "catch" => {
                    if matches!(stack.last(), Some(BlockKind::Case)) {
                        stack.pop();
                    } else if !stack.is_empty() {
                        stack.pop();
                    }
                }
                "case" => {
                    if matches!(stack.last(), Some(BlockKind::Case)) {
                        stack.pop();
                    }
                }
                _ => {}
            }
        }

        let indent = stack.len();
        for _ in 0..indent {
            out.push_str("    ");
        }
        out.push_str(trimmed);
        out.push('\n');

        // Variant names inside an `enum` body may coincide with keywords
        // (`match`, `if`, `case`, ...) and must not open a block.
        if in_enum {
            continue;
        }

        let opens_closure = trimmed.contains("fn(") && !trimmed.ends_with("end");

        match word {
            "match" => stack.push(BlockKind::Match),
            "case" => stack.push(BlockKind::Case),
            "enum" => stack.push(BlockKind::Enum),
            "if" | "else" | "while" | "repeat" | "for" | "fn" | "struct" | "try" | "catch" => {
                stack.push(BlockKind::Normal);
            }
            _ if opens_closure => {
                stack.push(BlockKind::Normal);
            }
            _ => {}
        }
    }

    out
}
