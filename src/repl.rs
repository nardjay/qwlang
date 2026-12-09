use std::env;
use std::fs;
use std::io::{self, Write};
use std::process::Command;

use crate::compile_to_rust;

pub fn run_repl() {
    println!(
        "QW v{} Interactive REPL — type :help for commands, :exit to quit",
        env!("CARGO_PKG_VERSION")
    );
    let mut history_defs = String::new();
    let mut block_buf = String::new();
    let mut depth: usize = 0;

    let stdin = io::stdin();
    loop {
        if depth == 0 {
            print!("qw> ");
        } else {
            print!("..  ");
        }
        let _ = io::stdout().flush();

        let mut line = String::new();
        if stdin.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();

        if depth == 0 {
            match trimmed {
                ":exit" | ":quit" => break,
                ":clear" => {
                    history_defs.clear();
                    println!("Cleared session state.");
                    continue;
                }
                ":help" => {
                    println!("Commands: :help, :clear, :exit");
                    continue;
                }
                "" => continue,
                _ => {}
            }
        }

        let first_word = trimmed.split_whitespace().next().unwrap_or("");
        if matches!(
            first_word,
            "if" | "while" | "repeat" | "for" | "fn" | "struct" | "enum" | "match" | "try"
        ) {
            depth += 1;
        } else if first_word == "end" && depth > 0 {
            depth -= 1;
        }

        block_buf.push_str(&line);
        if depth > 0 {
            continue;
        }

        let snippet = std::mem::take(&mut block_buf);
        let is_decl = matches!(
            snippet.trim_start().split_whitespace().next().unwrap_or(""),
            "var" | "const" | "fn" | "struct" | "enum" | "import"
        );

        let candidate = format!("{}\n{}", history_defs, snippet);
        match compile_to_rust(&candidate, "repl.qw", false) {
            Ok(rust_code) => {
                let tmp_dir = env::temp_dir().join("qw_repl");
                let _ = fs::create_dir_all(&tmp_dir);
                let rs = tmp_dir.join("repl.rs");
                let bin = tmp_dir.join(if cfg!(windows) { "repl.exe" } else { "repl_bin" });
                if fs::write(&rs, rust_code).is_ok() {
                    if let Ok(status) = Command::new("rustc").arg(&rs).arg("-o").arg(&bin).status() {
                        if status.success() {
                            let _ = Command::new(&bin).status();
                            if is_decl {
                                history_defs.push_str(&snippet);
                                history_defs.push('\n');
                            }
                        }
                    }
                }
            }
            Err(err) => eprintln!("{}", err),
        }
    }
}
