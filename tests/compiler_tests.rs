use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use qw::error::ErrorCategory;
use qw::fmt::format_qw;
use qw::lexer::Lexer;
use qw::token::TokenKind;
use qw::{check_source, compile_to_rust};

fn run_e2e(qw_source: &str, test_name: &str) -> String {
    let rust_code = compile_to_rust(qw_source, &format!("{}.qw", test_name), false)
        .expect("QW compilation to Rust should succeed");

    let tmp_dir = env::temp_dir().join(format!("qw_test_{}", test_name));
    let _ = fs::create_dir_all(&tmp_dir);
    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join(if cfg!(windows) { "main.exe" } else { "main_bin" });
    fs::write(&rs_path, rust_code).expect("write rs");

    let compile = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc must be installed to run e2e tests");
    assert!(
        compile.status.success(),
        "rustc failed:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let out = Command::new(&bin_path).output().expect("execute binary");
    assert!(
        out.status.success(),
        "binary exited with error:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn test_lexer_numbers_strings_comments_and_spans() {
    let src = "# comment\nvar x = 42\nvar y = 3.14\nsay 'hi'\nsay `ok`\n";
    let mut lexer = Lexer::new(src, "lex.qw");
    let tokens = lexer.tokenize().expect("lexing should succeed");
    assert!(tokens.iter().any(|t| t.kind == TokenKind::Int(42)));
    assert!(tokens.iter().any(|t| t.kind == TokenKind::Float(3.14)));
    assert!(tokens.iter().any(|t| t.kind == TokenKind::Str("hi".to_string())));
    assert!(tokens.iter().any(|t| t.kind == TokenKind::Str("ok".to_string())));
}

#[test]
fn test_interpolation_scanner_handles_nested_and_escaped_quotes() {
    let immediate = r#"say "value {"q"}""#;
    let tokens = Lexer::new(immediate, "interp.qw").tokenize().unwrap();
    assert!(tokens.iter().any(|t| {
        t.kind == TokenKind::Str(r#"value {"q"}"#.to_string())
    }));

    let escaped = r#"say "value {"a\"b"}""#;
    let tokens = Lexer::new(escaped, "interp.qw").tokenize().unwrap();
    assert!(tokens.iter().any(|t| {
        t.kind == TokenKind::Str(r#"value {"a\"b"}"#.to_string())
    }));

    assert_eq!(run_e2e(immediate, "interp_immediate_quote").trim(), "value q");
    assert_eq!(
        run_e2e(escaped, "interp_escaped_quote").trim(),
        "value a\"b"
    );
}

#[test]
fn test_empty_list_normal_and_strict() {
    let src = "var items = []\nsay len(items)\n";
    let rust = compile_to_rust(src, "empty.qw", false).expect("non-strict should compile");
    assert!(rust.contains("enum QwValue"));

    let err = check_source(src, "empty.qw", true).expect_err("strict mode must reject untyped []");
    assert_eq!(err.category, ErrorCategory::Semantic);

    let typed_src = "var items: list[int] = []\npush(items, 10)\nsay len(items)\n";
    let strict_rust = compile_to_rust(typed_src, "typed_empty.qw", true).expect("typed [] should pass strict");
    assert!(!strict_rust.contains("enum QwValue"));
}

#[test]
fn test_return_path_analysis() {
    let bad = r#"
fn check(x: int)
    if x > 0
        return x
    end
end
"#;
    let err = check_source(bad, "ret.qw", false).expect_err("missing else return must fail");
    assert_eq!(err.category, ErrorCategory::Semantic);

    let good = r#"
fn check(x: int) -> int
    if x > 0
        return x
    else
        return 0
    end
end
"#;
    check_source(good, "ret_ok.qw", true).expect("exhaustive return paths must pass");
}

#[test]
fn test_scoped_var_unified_no_cross_function_leak() {
    let src = r#"
fn helper()
    var x = 10
    x = "dyn_here"
    say x
end

fn main_typed() -> int
    var x = 42
    return x
end
"#;
    let rust = compile_to_rust(src, "scope.qw", false).expect("compile should succeed");
    assert!(rust.contains("fn qw_fn_main_typed() -> i64"));
}

#[test]
fn test_rust_reserved_keywords_in_struct_and_enum() {
    let src = r#"
enum Kind
    type
    match
    async
end

struct Node
    type: str
    ref: int
    loop: bool
    move: Kind
end

var n = Node { type: "root", ref: 1, loop: true, move: Kind.async }
say n.type
"#;
    let rust = compile_to_rust(src, "kw.qw", true).expect("keywords should be safely escaped");
    assert!(rust.contains("pub qw_f_type: String"));
    assert!(rust.contains("QwV_async"));
}

#[test]
fn test_safe_list_index_and_dict_compound_assign() {
    let src = r#"
var nums = [10, 20, 30]
nums[1] += 5
say nums[1]

var d = { score: 10 }
d.score += 15
say d.score
"#;
    let rust = compile_to_rust(src, "assign.qw", false).expect("compile should succeed");
    assert!(rust.contains("qw_list_set(&mut qw_v_nums"));
    assert!(rust.contains("qw_key_of(&QwValue::Str(\"score\".to_string()))"));
}

#[test]
fn test_formatter_match_case_idempotent() {
    let raw = "match x\ncase 1\nsay \"one\"\ncase 2\nsay \"two\"\nelse\nsay \"other\"\nend\n";
    let first = format_qw(raw);
    let second = format_qw(&first);
    assert_eq!(first, second);
    assert!(first.contains("match x\n    case 1\n        say \"one\"\n"));
}

#[test]
fn test_e2e_fibonacci_and_spawn() {
    let src = r#"
fn fib(n: int) -> int
    if n <= 1
        return n
    end
    return fib(n - 1) + fib(n - 2)
end

var t = spawn fib(10)
say join_task(t)
"#;
    let out = run_e2e(src, "e2e_fib");
    assert_eq!(out.trim(), "55");
}

#[test]
fn test_formatter_enum_variants_are_not_block_openers() {
    let raw = "enum Kind\ntype\nmatch\nif\ncase\nasync\nend\n\nvar k = Kind.async\nsay k\n";
    let first = format_qw(raw);
    assert_eq!(
        first,
        "enum Kind\n    type\n    match\n    if\n    case\n    async\nend\n\nvar k = Kind.async\nsay k\n",
        "enum variants named after keywords must stay at body indentation"
    );
    assert_eq!(first, format_qw(&first), "formatting must be idempotent");
}

#[test]
fn test_formatter_closure_argument_indentation() {
    let raw = "var f = apply_twice(5, fn(x: int) -> int\nreturn x * 2\nend)\nsay f\n";
    let first = format_qw(raw);
    assert_eq!(
        first,
        "var f = apply_twice(5, fn(x: int) -> int\n    return x * 2\nend)\nsay f\n",
        "`end)` must close the closure block"
    );
    assert_eq!(first, format_qw(&first), "formatting must be idempotent");
}

#[test]
fn test_closure_variable_call_uses_var_prefix() {
    let src = r#"
fn apply_twice(val: int, func) -> int
    return func(func(val))
end

var res = apply_twice(5, fn(x: int) -> int
    return x * 2
end)
say res
"#;
    let rust = compile_to_rust(src, "closure.qw", false).expect("closure call should compile");
    assert!(
        rust.contains("qw_v_func(qw_v_func("),
        "calling a closure parameter must use the variable, got:\n{}",
        rust
    );
    assert!(!rust.contains("qw_fn_func("), "must not emit a function call for a closure variable");
    assert_eq!(run_e2e(src, "e2e_closure").trim(), "20");
}

#[test]
fn test_enum_display_strips_internal_prefix() {
    let src = r#"
enum Kind
    type
    match
    async
end

var k = Kind.async
say k
say "kind = {k}"
"#;
    let rust = compile_to_rust(src, "enum_display.qw", true).expect("enum compile should succeed");
    assert!(rust.contains("impl std::fmt::Display for qw_e_Kind"));
    let out = run_e2e(src, "e2e_enum_display");
    assert_eq!(out.trim(), "async\nkind = async");
}

#[test]
fn test_range_loops_and_const_and_http_post() {
    let src = r#"
const LIMIT = 5
var sum = 0
for i in 0..LIMIT
    sum += i
end
for j in 1..=3
    sum += j
end
say sum
var resp = http_post("http://127.0.0.1:8080/api", "hello")
say resp
"#;
    let rust = compile_to_rust(src, "v4.qw", true).expect("strict v4 compile should succeed");
    assert!(rust.contains("let qw_v_LIMIT: i64 = 5;"));
    assert!(rust.contains("for qw_v_i in (0..qw_v_LIMIT)"));
    assert!(rust.contains("for qw_v_j in (1..=3)"));
    assert!(rust.contains("qw_http_post("));
}

#[test]
fn test_native_ui_codegen_and_documented_example() {
    let gui_source = include_str!("../examples/gui_counter/main.qw");
    let gui_rust = compile_to_rust(gui_source, "gui_counter/main.qw", true)
        .expect("the QW calculator should pass strict QW compilation");
    for expected in [
        "#[macroquad::main(\"QW Calculator\")]",
        "use macroquad::prelude::*;",
        "qw_gui_window(420, 540, move ||",
        "qw_gui_text(",
        "qw_gui_button(",
    ] {
        assert!(
            gui_rust.contains(expected),
            "generated GUI Rust should contain `{expected}`"
        );
    }

    let invalid_title = r#"
import std.ui
var title = "not a literal"
ui.window(title, 640, 480, fn()
end)
"#;
    let err = compile_to_rust(invalid_title, "gui_title.qw", true)
        .expect_err("native window title must be a string literal");
    assert!(err.message.contains("string literal"));
}

#[test]
fn test_function_type_annotations_and_closure_returning_closure() {
    let src = r#"
fn make_adder(base: int) -> fn(int) -> int
    return fn(x: int) -> int
        return x + base
    end
end

var add5 = make_adder(5)
say add5(3)
"#;
    let rust = compile_to_rust(src, "fnty.qw", true)
        .expect("function type annotations must compile in strict mode");
    assert!(
        rust.contains("fn qw_fn_make_adder(mut qw_v_base: i64) -> impl Fn(i64) -> i64"),
        "the `fn(int) -> int` return type must become `impl Fn(i64) -> i64`, got:\n{}",
        rust
    );
    assert_eq!(run_e2e(src, "e2e_fnty").trim(), "8");
}

#[test]
fn test_closure_stored_in_local_variable_is_callable() {
    let src = r#"
fn apply_twice() -> int
    var f = fn(z: int) -> int
        return z * 2
    end
    return f(f(3))
end

say apply_twice()
"#;
    let rust = compile_to_rust(src, "local_closure.qw", true)
        .expect("a closure bound to a local variable must compile");
    assert!(
        rust.contains("qw_v_f(qw_v_f("),
        "calling a local closure must use the variable prefix, got:\n{}",
        rust
    );
    assert_eq!(run_e2e(src, "e2e_local_closure").trim(), "12");
}

#[test]
fn test_lsp_hover_completion_and_diagnostics() {
    use std::io::Write as _;
    use std::process::{Command as ProcCommand, Stdio};

    let good_uri = "file:///tmp/qw_lsp_good.qw";
    let bad_uri = "file:///tmp/qw_lsp_bad.qw";

    let good = "var total = 0\nfn area(w: int, h: int) -> int\n    return w * h\nend\nvar box = area(2, 3)\nsay box\n";
    let bad = "say missing_thing\n";

    fn frame(body: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", body.as_bytes().len(), body)
    }

    // The document text goes inside a JSON string, so newlines and quotes must
    // be escaped; the server parses requests as JSON and rejects raw control
    // characters the same way a real client's payload would.
    fn json_text(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    }

    let stream = format!(
        "{}{}{}{}{}{}{}{}",
        frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{},"initializationOptions":{"strict":false}}}"#),
        frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"qw","version":1,"text":"{}"}}}}}}"#,
            good_uri,
            json_text(good)
        )),
        frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"qw","version":1,"text":"{}"}}}}}}"#,
            bad_uri,
            json_text(bad)
        )),
        // hover over `box` (line 4, character 5)
        frame(&format!(r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":4,"character":5}}}}}}"#, good_uri)),
        // hover over `area` (line 1, character 4)
        frame(&format!(r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":1,"character":4}}}}}}"#, good_uri)),
        // completion at the top of the file
        frame(&format!(r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":0,"character":0}}}}}}"#, good_uri)),
        // signature help inside `area(2, |` -> second parameter active
        frame(&format!(
            r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/signatureHelp","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":4,"character":18}}}}}}"#,
            good_uri
        )),
        frame(r#"{"jsonrpc":"2.0","id":9,"method":"shutdown"}"#),
    );

    let mut child = ProcCommand::new(env!("CARGO_BIN_EXE_qw"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("qw lsp must start");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(stream.as_bytes())
        .expect("write requests");
    drop(child.stdin.take());
    let out = child.wait_with_output().expect("qw lsp should exit after shutdown");
    let all = String::from_utf8_lossy(&out.stdout).to_string();

    assert!(
        all.contains(r#""hoverProvider":true"#),
        "initialize must advertise hover:\n{}",
        all
    );
    assert!(
        all.contains(r#""completionProvider""#),
        "initialize must advertise completion:\n{}",
        all
    );

    // Diagnostics: clean file -> empty array, broken file -> the real message.
    assert!(
        all.contains(r#""diagnostics":[]"#),
        "valid document must publish zero diagnostics:\n{}",
        all
    );
    assert!(
        all.contains("Undefined variable: missing_thing"),
        "broken document must publish a diagnostic:\n{}",
        all
    );

    // Hover: inferred variable type and function signature.
    assert!(
        all.contains("var box: int"),
        "hover on an inferred variable must show its type:\n{}",
        all
    );
    assert!(
        all.contains("fn area(int, int) -> int"),
        "hover on a function must show its signature:\n{}",
        all
    );

    // Completion: user function + a builtin + a keyword all present.
    assert!(all.contains(r#""label":"area""#), "completion must include user fns:\n{}", all);
    assert!(all.contains(r#""label":"http_get""#), "completion must include builtins:\n{}", all);
    assert!(
        all.contains(r#""label":"struct""#),
        "completion must include keywords:\n{}",
        all
    );
    // Builtins must arrive with their signature plus the runtime caveat documented.
    assert!(
        all.contains(r#""label":"json_stringify""#)
            && all.contains(r#""detail":"json_stringify(value) -> str""#),
        "builtins must carry signatures:\n{}",
        all
    );
    assert!(
        all.contains("Print the prompt, then read one line"),
        "builtin docs must describe runtime behaviour:\n{}",
        all
    );

// Signature help must activate inside an open call with the right parameter.
    assert!(
        all.contains(r#""activeParameter":1"#) && all.contains("fn area(int, int) -> int"),
        "signatureHelp must report the active parameter:\n{}",
        all
    );

    // Every emitted frame must be well-formed JSON. Hand-rolling the check keeps
    // the crate dependency-free; it exists because a lost `]` in a format string
    // once made diagnostics silently unparseable on the client.
    for frame in all.split("Content-Length:").skip(1) {
        let body = match frame.find("\r\n\r\n") {
            Some(i) => &frame[i + 4..],
            None => continue,
        };
        assert!(
            json_is_well_formed(body.trim()),
            "server emitted malformed JSON:\n{}",
            body.trim()
        );
    }
}

#[test]
fn test_lsp_completion_survives_unparsable_edit() {
    use std::io::Write as _;
    use std::process::{Command as ProcCommand, Stdio};

    let uri = "file:///tmp/qw_lsp_partial.qw";
    fn frame(body: &str) -> String {
        format!(
            "Content-Length: {}\r\n\r\n{}",
            body.as_bytes().len(),
            body
        )
    }
    // The JSON text field needs double escaping: the Rust string must contain
    // a literal backslash-n and backslash-quote so the wire payload is JSON.
    let q = "\\\"";
    let br = "\\n";
    let src = format!(
        "struct User{}    age: int{}    name: str{}end{}var u = User {{ age: 1, name: {}x{} }}{}",
        br, br, br, br, q, q, br
    );
    let good = format!("{}say u", src,);
    let broken = format!("{}say u.", src);
    let stream = format!(
        "{}{}{}{}{}",
        frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#),
        frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"qw","version":1,"text":"{}"}}}}}}"#,
            uri, good
        )),
        frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            uri, broken
        )),
        frame(&format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":5,"character":6}}}}}}"#,
            uri
        )),
        frame(r#"{"jsonrpc":"2.0","id":9,"method":"shutdown"}"#),
    );

    let mut child = ProcCommand::new(env!("CARGO_BIN_EXE_qw"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("qw lsp must start");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let all = String::from_utf8_lossy(&out.stdout).to_string();

    // The last edit cannot be parsed at all, so the previous symbol table must
    // be reused: field completion has to keep working mid-keystroke.
    assert!(
        all.contains(r#""label":"age""#) && all.contains(r#""label":"name""#),
        "completion must survive an unparsable edit:\n{}",
        all
    );

    // didChange must republish: one notification when opened, one for the edit.
    assert_eq!(
        all.matches("publishDiagnostics").count(),
        2,
        "every edit must refresh diagnostics:\n{}",
        all
    );
}

/// Minimal JSON validator (no dependencies) used to assert that every frame the
/// language server writes is structurally sound.
fn json_is_well_formed(s: &str) -> bool {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0usize;

    fn skip_ws(b: &[char], i: &mut usize) {
        while *i < b.len() && b[*i].is_whitespace() {
            *i += 1;
        }
    }
    fn string(b: &[char], i: &mut usize) -> bool {
        if *i >= b.len() || b[*i] != '"' {
            return false;
        }
        *i += 1;
        while *i < b.len() {
            match b[*i] {
                '\\' => *i += 2,
                '"' => {
                    *i += 1;
                    return true;
                }
                _ => *i += 1,
            }
        }
        false
    }
    fn value(b: &[char], i: &mut usize) -> bool {
        skip_ws(b, i);
        if *i >= b.len() {
            return false;
        }
        match b[*i] {
            '{' => {
                *i += 1;
                skip_ws(b, i);
                if *i < b.len() && b[*i] == '}' {
                    *i += 1;
                    return true;
                }
                loop {
                    skip_ws(b, i);
                    if !string(b, i) {
                        return false;
                    }
                    skip_ws(b, i);
                    if *i >= b.len() || b[*i] != ':' {
                        return false;
                    }
                    *i += 1;
                    if !value(b, i) {
                        return false;
                    }
                    skip_ws(b, i);
                    if *i < b.len() && b[*i] == ',' {
                        *i += 1;
                        continue;
                    }
                    if *i < b.len() && b[*i] == '}' {
                        *i += 1;
                        return true;
                    }
                    return false;
                }
            }
            '[' => {
                *i += 1;
                skip_ws(b, i);
                if *i < b.len() && b[*i] == ']' {
                    *i += 1;
                    return true;
                }
                loop {
                    if !value(b, i) {
                        return false;
                    }
                    skip_ws(b, i);
                    if *i < b.len() && b[*i] == ',' {
                        *i += 1;
                        continue;
                    }
                    if *i < b.len() && b[*i] == ']' {
                        *i += 1;
                        return true;
                    }
                    return false;
                }
            }
            '"' => string(b, i),
            't' | 'f' | 'n' => {
                for want in ["true", "false", "null"] {
                    let w: Vec<char> = want.chars().collect();
                    if *i + w.len() <= b.len() && b[*i..*i + w.len()] == w[..] {
                        *i += w.len();
                        return true;
                    }
                }
                false
            }
            c if c == '-' || c.is_ascii_digit() => {
                let start = *i;
                while *i < b.len()
                    && (b[*i].is_ascii_digit()
                        || matches!(b[*i], '-' | '+' | '.' | 'e' | 'E'))
                {
                    *i += 1;
                }
                *i > start
            }
            _ => false,
        }
    }

    let ok = value(&b, &mut i);
    skip_ws(&b, &mut i);
    ok && i == b.len()
}

#[test]
fn test_multi_file_dotted_import_and_module_vars() {
    let dir = env::temp_dir().join("qw_test_multifile");
    let _ = fs::create_dir_all(dir.join("lib"));
    fs::write(dir.join("lib/helpers.qw"), "var count = 3\nfn greet(name: str) -> str\n    return \"hi \" + name\nend\n").unwrap();
    let main = dir.join("main.qw");
    fs::write(&main, "import lib.helpers\nsay helpers.greet(\"Ana\")\nsay helpers.count\nhelpers.count = 9\nsay helpers.count\n").unwrap();
    let src = fs::read_to_string(&main).unwrap();
    let res = check_source(&src, main.to_str().unwrap(), true);
    assert!(res.is_ok(), "check failed: {:?}", res.err().map(|e| e.to_string()));
}

#[test]
fn test_imported_struct_and_enum_types_work() {
    let dir = env::temp_dir().join("qw_test_imported_types");
    let _ = fs::create_dir_all(&dir);
    fs::write(dir.join("shapes.qw"), "struct Pt\n    x: int\n    y: int\nend\nenum Color\n    Red\n    Green\nend\nfn origin() -> Pt\n    return Pt { x: 0, y: 0 }\nend\n").unwrap();
    let main = dir.join("main.qw");
    let src = "import shapes\nvar p: shapes.Pt = shapes.origin()\nvar q = shapes.Pt { x: 5, y: 2 }\nsay q.y\nvar c = shapes.Color.Green\nmatch c\ncase shapes.Color.Red\n    say \"r\"\ncase shapes.Color.Green\n    say \"g\"\nend\n";
    fs::write(&main, src).unwrap();
    let res = check_source(src, main.to_str().unwrap(), true);
    assert!(res.is_ok(), "check failed: {:?}", res.err().map(|e| e.to_string()));
}

#[test]
fn test_imported_constants_are_namespaced() {
    let dir = env::temp_dir().join("qw_test_imported_constants");
    let _ = fs::create_dir_all(&dir);
    fs::write(
        dir.join("config.qw"),
        "const BASE: int = 7\nconst LIMIT: int = BASE + 1\n",
    )
    .unwrap();
    let main = dir.join("main.qw");
    let src = "import config\nsay config.LIMIT\n";
    fs::write(&main, src).unwrap();

    assert!(check_source(src, main.to_str().unwrap(), true).is_ok());
    let rust = compile_to_rust(src, main.to_str().unwrap(), true).unwrap();
    assert!(
        rust.contains("let qw_v_config__BASE: i64 = 7;"),
        "{}",
        rust
    );
    // Codegen parenthesises sub-expressions by precedence, so compare the
    // statement with the cosmetic parentheses removed.
    let flat = rust.replace('(', "").replace(')', "");
    // Integer arithmetic is emitted through the checked helpers.
    assert!(
        flat.contains("let qw_v_config__LIMIT: i64 = qw_int_addqw_v_config__BASE, 1;"),
        "{}",
        rust
    );
    assert!(rust.contains("qw_v_config__LIMIT"), "{}", rust);

    let rs_path = dir.join("generated.rs");
    let bin_path = dir.join(if cfg!(windows) { "generated.exe" } else { "generated" });
    fs::write(&rs_path, rust).unwrap();
    let compile = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc must be installed");
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let output = Command::new(&bin_path).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "8");
}

#[test]
fn test_consts_reference_module_globals() {
    let dir = env::temp_dir().join("qw_test_const_global_refs");
    let _ = fs::create_dir_all(&dir);
    // A module constant initializes from another module binding, and a closure
    // parameter shadows the module global `scale` without stealing its name.
    fs::write(
        dir.join("model.qw"),
        "var scale = 3\nconst SCALED: int = scale * 2\nconst DOUBLE = fn(scale: int) -> int\n    return scale + 1\nend\n",
    )
    .unwrap();
    let main = dir.join("main.qw");
    let src = "import model\nsay model.SCALED\nsay model.DOUBLE(10)\nsay model.scale\n";
    fs::write(&main, src).unwrap();
    let rust = compile_to_rust(src, main.to_str().unwrap(), true)
        .unwrap_or_else(|e| panic!("module global refs should compile: {}", e));
    let flat = rust.replace('(', "").replace(')', "");
    assert!(
        flat.contains("let qw_v_model__SCALED: i64 = qw_int_mulqw_v_model__scale, 2;"),
        "{}",
        rust
    );
    // The closure's own parameter must stay `qw_v_scale`, not the namespaced global.
    assert!(rust.contains("qw_int_add(qw_v_scale, 1)"), "{}", rust);

    let rs_path = dir.join("gen.rs");
    let bin_path = dir.join(if cfg!(windows) { "gen.exe" } else { "gen" });
    fs::write(&rs_path, &rust).unwrap();
    let compile = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc must be installed");
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let out = Command::new(&bin_path).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "6\n11\n3");
}

#[test]
fn test_strict_checks_call_argument_types() {
    // A user function argument must match its declared parameter.
    let err = qw::check_source(
        "fn f(x: int) -> int\n    return x\nend\nsay f(\"s\")\n",
        "t.qw",
        true,
    )
    .expect_err("strict mode must reject a str passed to an int parameter");
    assert!(
        err.to_string()
            .contains("Function 'f' argument 1 expects 'int', got 'str'"),
        "{}",
        err
    );

    // Imported module functions are checked too, and spelled the way the user wrote them.
    let dir = env::temp_dir().join("qw_test_arg_types");
    let _ = fs::create_dir_all(&dir);
    fs::write(dir.join("nums.qw"), "fn even(v: int) -> bool\n    return v % 2 == 0\nend\n").unwrap();
    let main = dir.join("main.qw");
    let src = "import nums\nsay nums.even(\"x\")\n";
    fs::write(&main, src).unwrap();
    let err = qw::check_source(src, main.to_str().unwrap(), true)
        .expect_err("module function arguments must be checked");
    assert!(
        err.to_string()
            .contains("Function 'nums.even' argument 1 expects 'int', got 'str'"),
        "{}",
        err
    );

    // Element types are checked, but a bare `list` parameter accepts any list,
    // and an int literal still widens for a float parameter.
    assert!(qw::check_source(
        "fn g(v: list[int]) -> int\n    return len(v)\nend\nsay g([\"a\"])\n",
        "t.qw",
        true
    )
    .is_err());
    assert!(qw::check_source(
        "fn g(v: list) -> int\n    return len(v)\nend\nsay g([\"a\"])\nsay g([1])\n",
        "t.qw",
        true
    )
    .is_ok());
    assert!(qw::check_source(
        "fn h(x: float) -> int\n    return int(x)\nend\nsay h(3)\n",
        "t.qw",
        true
    )
    .is_ok());
    // Relaxed mode keeps its dynamic fallback behaviour.
    assert!(qw::check_source(
        "fn f(x: int) -> int\n    return x\nend\nsay f(\"s\")\n",
        "t.qw",
        false
    )
    .is_ok());
}

#[test]
fn test_const_type_annotation_is_checked() {
    let err = qw::check_source("const X: str = 1\nsay X\n", "t.qw", true)
        .expect_err("a mismatched const annotation must be rejected in strict mode");
    assert!(
        err.to_string().contains("Strict type mismatch for constant 'X'"),
        "{}",
        err
    );
    // An int constant annotated float is widened, like `var`.
    assert!(qw::check_source("const F: float = 2\nsay F * 2.5\n", "t.qw", true).is_ok());
}

#[test]
fn test_import_clash_and_cycle_warnings() {
    use qw::modules::resolve_imports_warn;
    use qw::parser::Parser;
    use qw::lexer::Lexer;
    let dir = env::temp_dir().join("qw_test_warnings");
    let _ = fs::create_dir_all(&dir);
    fs::write(dir.join("util.qw"), "import other\nfn greet(name: str) -> str\n    return name\nend\n").unwrap();
    fs::write(dir.join("other.qw"), "import util\nfn tick() -> int\n    return 1\nend\n").unwrap();
    fs::write(dir.join("util2.qw"), "fn greet(name: str) -> str\n    return name\nend\n").unwrap();
    let main = dir.join("main.qw");
    let src = "import util\nimport util2\nfn greet(name: str) -> str\n    return name\nend\nsay greet(\"x\")\n";
    fs::write(&main, src).unwrap();
    let file = main.to_str().unwrap();
    let prog = Parser::new(Lexer::new(src, file).tokenize().unwrap(), file).parse().unwrap();
    let (_, warnings) = resolve_imports_warn(prog, file).unwrap();
    assert!(warnings.iter().any(|w| w.contains("'greet' is defined in main.qw and in module 'util'")), "{:?}", warnings);
    assert!(warnings.iter().any(|w| w.contains("'greet' is defined in modules")), "{:?}", warnings);
    assert!(warnings.iter().any(|w| w.contains("import cycle: util.qw -> other.qw -> util.qw")), "{:?}", warnings);
}

#[test]
fn test_float_math_on_literals_builds() {
    let out = run_e2e("say floor(2.7)\nsay sqrt(16.0)\nsay abs(-3.5)\nsay ceil(2.1)\n", "float_literal_math");
    assert_eq!(out, "2\n4\n3.5\n3\n");
}

#[test]
fn test_untyped_list_param_builds() {
    let src = "fn total(xs: list) -> int\n    var t = 0\n    for x in xs\n        t = t + 1\n    end\n    return t\nend\nvar nums = [4, 5]\nsay total([1, 2, 3])\nsay total(nums)\nsay total([\"a\"])\n";
    let out = run_e2e(src, "untyped_list_param");
    assert_eq!(out, "3\n2\n1\n");
    assert!(check_source(src, "untyped_list_param.qw", true).is_ok());
}

#[test]
fn test_new_project_refuses_overwrite_and_bad_names() {
    use qw::cargo_bridge::{create_project_in, validate_project_name};
    let base = env::temp_dir().join("qw_test_new_project");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("exist")).unwrap();
    fs::write(base.join("exist").join("main.qw"), "say \"precious\"\n").unwrap();

    let err = create_project_in(&base, "exist").expect_err("must not overwrite main.qw");
    assert!(err.to_string().contains("already has a QW project"));
    assert_eq!(fs::read_to_string(base.join("exist").join("main.qw")).unwrap(), "say \"precious\"\n");

    for bad in ["../escape", "a/b", "x\"y", "", "1abc", "my app"] {
        assert!(validate_project_name(bad).is_err(), "should reject {:?}", bad);
    }
    assert!(validate_project_name("my-app_2").is_ok());

    create_project_in(&base, "fresh").expect("fresh name should work");
    assert!(base.join("fresh").join("main.qw").exists());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_signature_help_counts_only_own_commas() {
    use qw::lsp::signature_help;
    let src = "fn area(w: int, h: int) -> int\n    return w * h\nend\nfn pair(a: int, b: int) -> int\n    return a + b\nend\nsay area(pair(1, 2), 3)\n";
    let (_, table) = qw::check_with_symbols(src, "sig.qw", false);
    // cursor after `area(pair(1, 2), ` -> the active parameter is `h` (index 1), not 2
    let text = "say area(pair(1, 2), ";
    let out = signature_help(text, 0, text.len(), &table).expect("signature for area");
    assert!(out.contains("\"activeParameter\":1"), "wrong active parameter: {}", out);
    // cursor inside the nested call `pair(1, ` -> active parameter is `b` (index 1)
    let text2 = "say area(pair(1, ";
    let out2 = signature_help(text2, 0, text2.len(), &table).expect("signature for pair");
    assert!(out2.contains("\"activeParameter\":1"), "wrong active parameter: {}", out2);
}

#[test]
fn test_uri_percent_decoding() {
    use qw::lsp::percent_decode;
    assert_eq!(percent_decode("my%20dir/a.qw"), "my dir/a.qw");
    assert_eq!(percent_decode("caf%C3%A9.qw"), "café.qw");
    assert_eq!(percent_decode("bad%ZZ%2"), "bad%ZZ%2");
}

#[test]
fn test_lsp_utf16_columns_and_string_request_ids() {
    use qw::lsp::{char_to_utf16, request_id, utf16_to_char_index};
    // "😀" is 2 UTF-16 units but 1 char: 'b' is at UTF-16 column 3, char index 2.
    assert_eq!(utf16_to_char_index("a😀b", 3), 2);
    assert_eq!(char_to_utf16("a😀b", 2), 3);
    assert_eq!(utf16_to_char_index("abc", 99), 3);
    // String ids may contain commas and escaped quotes.
    assert_eq!(request_id(r#"{"jsonrpc":"2.0","id":"a,b","method":"x"}"#), r#""a,b""#);
    assert_eq!(request_id(r#"{"id":"q\"1,","method":"x"}"#), r#""q\"1,""#);
    assert_eq!(request_id(r#"{"id":42,"method":"x"}"#), "42");
    assert_eq!(request_id(r#"{"id":null}"#), "null");
    assert_eq!(
        request_id(r#"{ "method" : "x", "id" : "a,b" }"#),
        r#""a,b""#
    );
}

#[test]
fn test_private_module_fn_is_hidden_from_importers() {
    use qw::modules::resolve_imports_warn;
    use qw::parser::Parser;
    use qw::lexer::Lexer;
    let dir = env::temp_dir().join("qw_test_private");
    let _ = fs::create_dir_all(&dir);
    fs::write(dir.join("util.qw"), "fn hidden(x: int) -> int\n    return x + 1\nend\n\nprivate fn secret(x: int) -> int\n    return x * 2\nend\n\nfn open_api(x: int) -> int\n    return secret(x)\nend\n").unwrap();
    let file_of = |name: &str, src: &str| {
        let main = dir.join(name);
        fs::write(&main, src).unwrap();
        let file = main.to_str().unwrap().to_string();
        let prog = Parser::new(Lexer::new(src, &file).tokenize().unwrap(), &file).parse().unwrap();
        resolve_imports_warn(prog, &file)
    };
    // Calling a private module function with dot syntax is an error.
    let err = file_of("main_a.qw", "import util\nsay util.secret(1)\n").unwrap_err();
    assert!(err.to_string().contains("'secret' is private to module 'util'"), "{}", err);
    // A bare name does not resolve to a private module function.
    let b_src = "import util\nsay secret(1)\n";
    let b_file = dir.join("main_b.qw");
    fs::write(&b_file, b_src).unwrap();
    assert!(qw::check_source(b_src, b_file.to_str().unwrap(), false).is_err());
    // Public functions still work, and so do private calls inside the module.
    assert!(file_of("main_c.qw", "import util\nsay util.open_api(1)\nsay util.hidden(1)\n").is_ok());
}

#[test]
fn test_dict_value_type_is_checked() {
    // D6: `dict[str, int]` rejects a wrong literal value and a wrong later write.
    let bad_literal = "var d: dict[str, int] = {\"a\": \"x\"}\n";
    assert!(qw::check_source(bad_literal, "t.qw", false).is_err());
    let bad_write = "var e: dict[str, int] = {\"a\": 1}\ne[\"k\"] = \"bad\"\n";
    let err = qw::check_source(bad_write, "t.qw", false).unwrap_err();
    assert!(err.to_string().contains("dict values must be 'int'"), "{}", err);
    // Correct values, and untyped dicts, still pass.
    let good = "var e: dict[str, int] = {\"a\": 1}\ne[\"k\"] = 2\nvar g = {\"q\": 5}\ng[\"r\"] = \"any\"\n";
    assert!(qw::check_source(good, "t.qw", false).is_ok());
}

#[test]
fn test_untyped_closure_param_is_a_semantic_error() {
    // Previously this reached rustc and failed with E0282.
    let src = "var sq = fn(x) -> int\n    return x * x\nend\nsay sq(3)\n";
    let err = qw::check_source(src, "t.qw", false).unwrap_err();
    assert!(err.to_string().contains("Closure parameter 'x' needs a type"), "{}", err);
    let typed = "var sq = fn(x: int) -> int\n    return x * x\nend\n";
    assert!(qw::check_source(typed, "t.qw", false).is_ok());
}

#[test]
fn test_http_serve_body_passes_request_body_to_handler() {
    let port_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = port_listener.local_addr().unwrap().port();
    drop(port_listener);

    let src = format!(
        "http_serve_body({}, fn(m: str, p: str, b: str) -> str\n    return b\nend)\n",
        port
    );
    assert!(check_source(&src, "t.qw", false).is_ok());
    let rust = compile_to_rust(&src, "t.qw", false).unwrap();
    assert!(rust.contains("qw_http_serve_body("), "{}", rust);

    let tmp_dir = env::temp_dir().join(format!("qw_test_http_serve_body_{}", port));
    let _ = fs::create_dir_all(&tmp_dir);
    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join(if cfg!(windows) { "main.exe" } else { "main_bin" });
    fs::write(&rs_path, rust).expect("write HTTP server source");
    let compile = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc must be installed");
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));

    let mut server = Command::new(&bin_path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start HTTP server");

    let mut stream = None;
    for _ in 0..50 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            if s.write_all(b"POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 11\r\n\r\nhello world").is_ok() {
                stream = Some(s);
                break;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }

    if let Some(mut s) = stream {
        let mut response = Vec::new();
        let _ = s.read_to_end(&mut response);
        let response_text = String::from_utf8_lossy(&response);
        assert!(
            response_text.ends_with("hello world"),
            "server did not receive Content-Length body: {}",
            response_text
        );

        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s.write_all(b"POST /echo HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n").unwrap();
        let mut response = Vec::new();
        let _ = s.read_to_end(&mut response);
        let response_text = String::from_utf8_lossy(&response);
        assert!(
            response_text.ends_with("hello world"),
            "server did not decode chunked body: {}",
            response_text
        );
    } else {
        server.kill().ok();
        panic!("HTTP server did not accept connections");
    }

    server.kill().ok();
    let _ = server.wait();
}

/// Compiles and runs a program, returning (stdout, stderr, success).
fn run_e2e_raw(qw_source: &str, test_name: &str) -> (String, String, bool) {
    let rust_code = compile_to_rust(qw_source, &format!("{}.qw", test_name), false)
        .expect("QW compilation to Rust should succeed");
    let tmp_dir = env::temp_dir().join(format!("qw_raw_{}", test_name));
    let _ = fs::create_dir_all(&tmp_dir);
    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join(if cfg!(windows) { "main.exe" } else { "main_bin" });
    fs::write(&rs_path, rust_code).expect("write rs");
    let compile = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("rustc must be installed to run e2e tests");
    assert!(
        compile.status.success(),
        "rustc failed:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let out = Command::new(&bin_path).output().expect("execute binary");
    (
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
        out.status.success(),
    )
}

#[test]
fn test_dict_int_and_string_keys_stay_distinct() {
    // `5` and "5" used to be the same key: both were stringified, so the second
    // write silently overwrote the first.
    let src = r#"
var d = {}
d[5] = "int"
d["5"] = "str"
say d[5]
say d["5"]
say len(d)
var lit = {5: "int", "5": "str"}
say lit[5]
say lit["5"]
say len(lit)
"#;
    let out = run_e2e(src, "dict_key_typing");
    assert_eq!(out, "int\nstr\n2\nint\nstr\n2\n");
}

#[test]
fn test_dict_iteration_yields_untyped_keys() {
    let src = r#"
var d = {"a": 1}
for k in d
    say k
end
"#;
    let out = run_e2e(src, "dict_iter_keys");
    assert_eq!(out, "a\n");
}

#[test]
fn test_integer_overflow_is_a_qw_error() {
    // Used to wrap silently in release and to surface as a rustc failure for
    // constant-folded expressions.
    let src = r#"
try
    var big = 4611686018427387904
    var two = 2
    say big * two
catch
    say "overflow"
end
"#;
    let (stdout, stderr, ok) = run_e2e_raw(src, "int_overflow");
    assert!(ok, "catch should handle the overflow: {}", stderr);
    assert_eq!(stdout, "overflow\n");
    assert!(
        stderr.contains("QW Runtime Error: integer overflow"),
        "stderr: {}",
        stderr
    );
}

#[test]
fn test_runtime_error_has_no_rust_panic_banner() {
    let src = r#"
var nums = [1, 2]
say nums[5]
"#;
    let (_, stderr, ok) = run_e2e_raw(src, "panic_banner");
    assert!(!ok, "out-of-bounds read must fail");
    assert!(
        stderr.contains("QW Runtime Error: List index 5 out of bounds (len 2)"),
        "stderr: {}",
        stderr
    );
    assert!(
        !stderr.contains("panicked at") && !stderr.contains("backtrace"),
        "Rust panic banner leaked into user output: {}"
        , stderr
    );
}

#[test]
fn test_divide_by_zero_is_an_error() {
    let src = r#"
try
    say 1 / 0
catch
    say "caught"
end
"#;
    let (stdout, stderr, ok) = run_e2e_raw(src, "div_zero");
    assert_eq!(stdout, "caught\n", "stderr: {}", stderr);
    assert!(ok);
    assert!(stderr.contains("Division by zero"), "stderr: {}", stderr);
}

#[test]
fn test_strict_is_the_default_and_relaxed_opts_out() {
    // A dynamic fallback is rejected without a flag, and accepted with `relaxed`.
    let src = "var x = 1\nx = x + \"a\"\nsay x\n";
    assert!(compile_to_rust(src, "mix.qw", true).is_err());
    assert!(compile_to_rust(src, "mix.qw", false).is_ok());
}

#[test]
fn test_dict_field_access_round_trips() {
    // Field-style dict access and bracket access must agree on the same key.
    let src = r#"
var d = { score: 10, lives: 3 }
d.score += 5
d.newkey = 99
say "score={d.score} size={len(d)} new={d.newkey}"
say d["score"]
"#;
    let out = run_e2e(src, "dict_field_access");
    assert_eq!(out, "score=15 size=3 new=99\n15\n");
}

#[test]
fn test_float_and_int_keys_share_an_integral_key() {
    let src = r#"
var d = {}
d[1.0] = "float"
say d[1]
say len(d)
"#;
    let out = run_e2e(src, "dict_float_key");
    assert_eq!(out, "float\n1\n");
}

#[test]
fn test_capitalised_builtin_type_suggests_lowercase() {
    // `Dict` used to be read as a struct name, so it only failed later with a
    // confusing annotation mismatch.
    let err = compile_to_rust("var d: Dict = {}", "cap_dict.qw", true).unwrap_err();
    let msg = format!("{}", err);
    assert!(msg.contains("Unknown type"), "{}", msg);
    assert!(msg.contains("Did you mean"), "{}", msg);
}

#[test]
fn test_struct_types_still_parse() {
    let src = r#"
struct Point
    x: int
end

var p: Point = Point { x: 1 }
say p.x
"#;
    assert_eq!(run_e2e(src, "struct_type_still_works"), "1\n");
}
