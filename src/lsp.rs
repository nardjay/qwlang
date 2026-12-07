use std::collections::HashMap;
use std::io::{self, BufRead, Write};

use crate::check_with_symbols;
use crate::semantic::SymbolTable;

const KEYWORDS: [&str; 29] = [
    "say", "var", "const", "fn", "return", "if", "else", "end", "while", "repeat", "for", "in",
    "break", "continue", "struct", "enum", "match", "case", "spawn", "try", "catch", "throw",
    "import", "true", "false", "null", "and", "or", "not",
];

/// QW language server over stdio.
///
/// Supported: initialize / shutdown / exit, full text sync (open, change, save,
/// close), `textDocument/publishDiagnostics`, `textDocument/hover` (inferred
/// variable types, function signatures, struct and enum layouts),
/// `textDocument/completion` (user + builtin functions with documented runtime
/// behaviour, variables, struct fields after a dot, keywords) and
/// `textDocument/signatureHelp` (innermost open call, active parameter).
///
/// Diagnostics carry the first front-end error only, because the checker itself
/// stops at the first error. Strict mode is enabled by passing
/// `initializationOptions: { "strict": true }` from the client.
pub fn run_lsp() {
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut writer = io::BufWriter::new(stdout.lock());

    let mut docs: HashMap<String, String> = HashMap::new();
    let mut symbols: HashMap<String, SymbolTable> = HashMap::new();
    let mut strict = false;

    loop {
        let Some(msg) = read_message(&mut reader) else {
            return;
        };
        let method = extract_json_str(&msg, r#""method":""#).unwrap_or_default();

        match method.as_str() {
            "initialize" => {
                if let Some(opts) = msg.find(r#""initializationOptions""#) {
                    strict = msg[opts..].contains(r#""strict":true"#);
                }
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":{{"capabilities":{{"textDocumentSync":{{"openClose":true,"change":1,"save":{{"includeText":true}}}},"hoverProvider":true,"completionProvider":{{"triggerCharacters":[".", "("]}},"signatureHelpProvider":{{"triggerCharacters":["(", ","]}},"serverInfo":{{"name":"qw-language-server","version":"{}"}}}}}}}}"#,
                    request_id(&msg),
                    env!("CARGO_PKG_VERSION")
                );
                send(&mut writer, &body);
            }
            "textDocument/didOpen" => {
                let uri = extract_json_str(&msg, r#""uri":""#)
                    .unwrap_or_else(|| r#"file:///main.qw"#.into());
                let raw = extract_json_str(&msg, r#""text":""#).unwrap_or_default();
                let text = unescape_json_str(&raw);
                let path = uri_to_path(&uri);
                refresh(&uri, text, &path, strict, &mut docs, &mut symbols, &mut writer);
            }
            // Full text sync is advertised, so change/save carry the whole file.
            // Without this arm the editor would only ever show the diagnostics from
            // the moment the tab was opened.
            "textDocument/didChange" | "textDocument/didSave" => {
                let uri = extract_json_str(&msg, r#""uri":""#).unwrap_or_default();
                let raw = match extract_json_str(&msg, r#""text":""#) {
                    Some(t) => t,
                    None => continue,
                };
                let text = unescape_json_str(&raw);
                let path = uri_to_path(&uri);
                refresh(&uri, text, &path, strict, &mut docs, &mut symbols, &mut writer);
            }
            "textDocument/didClose" => {
                let uri = extract_json_str(&msg, r#""uri":""#).unwrap_or_default();
                docs.remove(&uri);
                symbols.remove(&uri);
                publish(&mut writer, &uri, r#"[]"#);
            }
            "textDocument/hover" => {
                let id = request_id(&msg);
                let uri = extract_json_str(&msg, r#""uri":""#).unwrap_or_default();
                let info = match (docs.get(&uri), symbols.get(&uri)) {
                    (Some(text), Some(table)) => {
                        let (line, col) = extract_position(&msg);
                        word_at(text, line, col).and_then(|w| {
                            // Prefer the catalogue entry for builtins: it documents
                            // the runtime behaviour, not just the shape.
                            let catalog = builtin_rows()
                                .into_iter()
                                .find(|r| r[0] == w)
                                .map(|r| {
                                    format!("{} - {}", r[2], r.get(3).copied().unwrap_or("builtin"))
                                });
                            catalog.or_else(|| table.describe(&w))
                        })
                    }
                    _ => None,
                };
                let result = match info {
                    Some(text) => format!(
                        r#"{{"contents":{{"kind":"markdown","value":"```qw\n{}\n```"}}}}"#,
                        escape_inner(&text)
                    ),
                    None => "null".to_string(),
                };
                let body = format!(r#"{{"jsonrpc":"2.0","id":{},"result":{}}}"#, id, result);
                send(&mut writer, &body);
            }
            "textDocument/signatureHelp" => {
                let id = request_id(&msg);
                let uri = extract_json_str(&msg, r#""uri":""#).unwrap_or_default();
                let result = match (docs.get(&uri), symbols.get(&uri)) {
                    (Some(text), Some(table)) => {
                        let (line, col) = extract_position(&msg);
                        signature_help(text, line, col, table)
                            .unwrap_or_else(|| "null".to_string())
                    }
                    _ => "null".to_string(),
                };
                let body = format!(r#"{{"jsonrpc":"2.0","id":{},"result":{}}}"#, id, result);
                send(&mut writer, &body);
            }
            "textDocument/completion" => {
                let id = request_id(&msg);
                let uri = extract_json_str(&msg, r#""uri":""#).unwrap_or_default();
                let items = match (docs.get(&uri), symbols.get(&uri)) {
                    (Some(text), Some(table)) => {
                        let (line, col) = extract_position(&msg);
                        completions(text, line, col, table)
                    }
                    _ => r#"[]"#.to_string(),
                };
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":{{"isIncomplete":false,"items":{}}}}}"#,
                    id, items
                );
                send(&mut writer, &body);
            }
            "shutdown" => {
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{},"result":null}}"#,
                    request_id(&msg)
                );
                send(&mut writer, &body);
                let _ = writer.flush();
            }
            "exit" => {
                let _ = writer.flush();
                return;
            }
            _ => {
                // Requests must always be answered, otherwise the editor waits
                // forever on features this server does not implement.
                let id = request_id(&msg);
                if msg.contains(r#""id":"#) {
                    let body = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"error":{{"code":-32601,"message":"MethodNotFound"}}}}"#,
                        id
                    );
                    send(&mut writer, &body);
                }
            }
        }
        let _ = writer.flush();
    }
}

fn read_message<R: BufRead>(reader: &mut R) -> Option<String> {
    let mut content_len: usize = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            return None;
        }
        let trimmed = header.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(val) = trimmed.strip_prefix("Content-Length:") {
            content_len = val.trim().parse().unwrap_or(0);
        }
    }
    if content_len == 0 {
        return Some(String::new());
    }
    let mut buf = vec![0u8; content_len];
    if reader.read_exact(&mut buf).is_err() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).to_string())
}

fn refresh<W: Write>(
    uri: &str,
    text: String,
    path: &str,
    strict: bool,
    docs: &mut HashMap<String, String>,
    symbols: &mut HashMap<String, SymbolTable>,
    writer: &mut W,
) {
    let (result, table) = check_with_symbols(&text, path, strict);
    // A half-typed file fails to parse, which would leave the symbol table empty
    // and kill hover/completion at exactly the moment you want them. Keep the
    // previous table in that case (stale beats useless).
    let table = if table.vars.is_empty()
        && table.fns.is_empty()
        && table.structs.is_empty()
        && table.enums.is_empty()
    {
        symbols.get(uri).cloned().unwrap_or_default()
    } else {
        table
    };
    docs.insert(uri.to_string(), text);
    symbols.insert(uri.to_string(), table);

    let diags = match result {
        Ok(()) => r#"[]"#.to_string(),
        Err(err) => {
            let line = err.line.saturating_sub(1);
            let col = err.column.saturating_sub(1);
            let severity = match err.category {
                crate::error::ErrorCategory::Io => 4,
                _ => 1,
            };
            let message = format!("[{}] {}", err.category, err.message);
            format!(
                r#"[{{"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}},"severity":{},"source":"qw","message":{}}}]"#,
                line,
                col,
                line,
                col + 1,
                severity,
                escape_json_str(&message)
            )
        }
    };
    publish(writer, uri, &diags);
}

fn publish<W: Write>(writer: &mut W, uri: &str, diags: &str) {
    let body = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":{},"diagnostics":{}}}}}"#,
        escape_json_str(uri),
        diags
    );
    send(writer, &body);
}

/// Completion/signature catalogue for the runtime builtins.
/// Rows are `name|kind|signature|documentation`; a raw string keeps the QW
/// examples readable (they contain quotes and backticks) with no escaping.
const BUILTIN_TABLE: &str = r###"
say|14|say <value>|Print a value plus a newline to stdout.
input|3|input(prompt: str) -> str|Read one line from stdin after printing a prompt. Returns null when stdin is closed or the typed value is not a string, so wrap it for arithmetic: parseInt(str(input("n"))).
len|3|len(list | str) -> int|Item count of a list, or character count of a string.
push|3|push(list, value)|Append one value to a list in place. No return value: say push(l, 1) prints null.
format|3|format(template, ...args) -> str|Fill `{}` placeholders left to right. Does not stringify nested lists or dicts for you; use json_encode for structured data.
str|3|str(value) -> str|Display form of any value. Required before `+` concatenation, because `"a" + 1` is a type error in QW.
int|3|int(value) -> int|Convert or parse an integer.
float|3|float(value) -> float|Convert or parse a float.
bool|3|bool(value) -> bool|Truthy conversion.
type_of|3|type_of(value) -> str|Runtime type name, for example "int", "float", "bool", "null".
abs|3|abs(n)|Absolute value.
min|3|min(a, b)|Smaller of two values.
max|3|max(a, b)|Larger of two values.
sum|3|sum(list)|Sum of a numeric list.
round|3|round(n) -> int|Round to the nearest integer.
sort|3|sort(list)|Sort a list in place.
reverse|3|reverse(list)|Reverse a list in place.
slice|3|slice(seq, start, end)|Sub-range of a string or list.
split|3|split(str, sep) -> list|Split a string into a list of pieces. Returns null for a non-string first argument.
replace|3|replace(str, from, to) -> str|Replace every occurrence of `from`.
contains|3|contains(seq, value) -> bool|Membership test for lists, dicts and strings.
find|3|find(str, needle) -> int|Index of the first occurrence, or null when absent.
upper|3|upper(str) -> str|Uppercase copy.
lower|3|lower(str) -> str|Lowercase copy.
chars|3|chars(str) -> list|List of one-character strings.
lines|3|lines(str) -> list|Split on newlines.
words|3|words(str) -> list|Split on whitespace.
read_file|3|read_file(path) -> str|Read a whole file as text. Exits the program with a message when the path cannot be read, so check existence first if that is harsh.
write_file|3|write_file(path, text)|Overwrite a text file.
append_file|3|append_file(path, text)|Append to a text file.
delete_file|3|delete_file(path) -> bool|Delete a file when it exists.
exists|3|exists(path) -> bool|Whether a path exists.
list_dir|3|list_dir(path) -> list|Directory entry names.
json_encode|3|json_encode(value) -> str|Serialize a value as JSON with the runtime escaping strings for you. Prefer this over hand-building JSON with format().
json_decode|3|json_decode(text) -> value|Parse JSON text into a value; dict lookups on the result need dot syntax (d.name).
http_get|3|http_get(url) -> str|GET a URL. http:// is served by std::net::TcpStream with no dependencies; https:// shells out to curl.
http_post|3|http_post(url, body) -> str|POST a body to a URL using the same transport rules as http_get.
http_serve|3|http_serve(port, handler)|Serve HTTP on a port and call handler(request) per request.
spawn|3|spawn(fn) -> task|Run a function on a new thread. Collect it with join_task.
join_task|3|join_task(handle)|Wait for a spawned task and return its value.
task_yield|3|task_yield()|Yield the current thread.
time_now|3|time_now() -> float|Unix time in seconds.
elapsed_ms|3|elapsed_ms(start) -> float|Milliseconds elapsed since a time_now value.
now_ms|3|now_ms() -> float|Monotonic millisecond timestamp.
rand|3|rand(low, high) -> int|Inclusive random integer in range.
seed_rand|3|seed_rand(value)|Seed the random source.
env_var|3|env_var(name) -> str|Read an environment variable.
process_exit|3|process_exit(code)|Terminate the program with an exit code.
run_cmd|3|run_cmd(command) -> str|Run a shell command and capture its output.
parse_int|3|parse_int(str) -> int|Parse an integer, returning 0 when invalid.
parse_float|3|parse_float(str) -> float|Parse a float, returning 0.0 when invalid.
"###;

fn json_item(label: &str, kind: i32, detail: Option<&str>, doc: Option<&str>) -> String {
    let mut s = String::from(r#"{"label":"#);
    s.push_str(&escape_json_str(label));
    s.push_str(r#","kind":"#);
    s.push_str(&kind.to_string());
    if let Some(d) = detail {
        s.push_str(r#","detail":"#);
        s.push_str(&escape_json_str(d));
    }
    if let Some(d) = doc {
        s.push_str(r#","documentation":"#);
        s.push_str(&escape_json_str(d));
    }
    s.push('}');
    s
}

fn builtin_rows() -> Vec<Vec<&'static str>> {
    BUILTIN_TABLE
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.split('|').collect::<Vec<&str>>())
        .filter(|r| r.len() >= 3)
        .collect()
}

fn kind_of(row: &[&str]) -> i32 {
    row.get(1).and_then(|k| k.parse::<i32>().ok()).unwrap_or(3)
}

fn completions(text: &str, line: usize, col: usize, table: &SymbolTable) -> String {
    let mut items: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let before = line_prefix(text, line, col);

    // Only the identifier fragment to the LEFT of the cursor filters the list.
    // (word_at also matches forward, which would drop valid completions.)
    let prefix: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect::<Vec<char>>()
        .iter()
        .rev()
        .collect();
    let matches = |name: &str| prefix.is_empty() || name.to_lowercase().contains(&prefix.to_lowercase());

    let mut add = |label: &str, kind: i32, detail: Option<String>, doc: Option<&str>| {
        if !matches(label) || seen.iter().any(|s| s == label) {
            return;
        }
        seen.push(label.to_string());
        items.push(json_item(
            label,
            kind,
            detail.as_deref(),
            doc,
        ));
    };

    // `user.` -> fields of that variable's struct (or variants of its enum).
    if let Some(dot) = before.rfind('.') {
        let tail = &before[dot + 1..];
        if !tail.chars().any(char::is_whitespace) {
            let head = before[..dot].trim_end();
            let head_word = head
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                .next()
                .unwrap_or("");
            let owner = table
                .vars
                .get(head_word)
                .cloned()
                .or_else(|| table.structs.get(head_word).map(|_| head_word.to_string()))
                .or_else(|| table.enums.get(head_word).map(|_| head_word.to_string()));
            if let Some(owner) = owner {
                if let Some(fields) = table.structs.get(&owner) {
                    let mut out: Vec<String> = Vec::new();
                    for (name, ty) in fields {
                        out.push(json_item(name, 5, Some(ty), Some("field")));
                    }
                    return format!("[{}]", out.join(","));
                }
                if let Some(variants) = table.enums.get(&owner) {
                    let mut out: Vec<String> = Vec::new();
                    for (name, payload) in variants {
                        let detail = if payload.is_empty() {
                            format!("{}::{}", owner, name)
                        } else {
                            format!("{}::{}({})", owner, name, payload.join(", "))
                        };
                        out.push(json_item(name, 13, Some(&detail), Some("enum variant")));
                    }
                    return format!("[{}]", out.join(","));
                }
            }
        }

        // A plain dot with no owner: still show the generic list below.
    }

    let rows = builtin_rows();
    // The curated catalogue wins over the analyzer's generated signature: it
    // documents what the runtime actually does (nulls, exits, transport choices).
    for (name, sig) in &table.fns {
        match rows.iter().find(|r| r[0] == *name) {
            Some(r) => add(
                name,
                3,
                Some(r[2].to_string()),
                Some(r.get(3).copied().unwrap_or("builtin")),
            ),
            None => add(name, 3, Some(sig.clone()), Some("function in this file")),
        }
    }
    for (name, ty) in &table.vars {
        add(name, 6, Some(ty.clone()), Some("local variable"));
    }
    for name in table.structs.keys() {
        add(name, 22, Some("struct".to_string()), Some("struct type"));
    }
    for name in table.enums.keys() {
        add(name, 13, Some("enum".to_string()), Some("enum type"));
    }
    for row in &rows {
        let name = row[0];
        let sig = row[2];
        let doc = row.get(3).copied().unwrap_or("builtin");
        add(name, kind_of(row), Some(sig.to_string()), Some(doc));
    }
    for kw in KEYWORDS.iter() {
        add(kw, 14, None, None);
    }
    format!("[{}]", items.join(","))
}

/// Parameter labels of a signature such as `input(prompt: str) -> str` or
/// `fn area(int, int) -> int`.
fn param_names(sig: &str) -> Vec<String> {
    let open = match sig.find('(') {
        Some(i) => i,
        None => return Vec::new(),
    };
    let close = match sig[open..].find(')') {
        Some(i) => open + i,
        None => return Vec::new(),
    };
    let inner = sig[open + 1..close].trim();
    if inner.is_empty() {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|p| {
            let p = p.trim();
            match p.find(':') {
                Some(i) => p[..i].trim().to_string(),
                None => p.to_string(),
            }
        })
        .collect()
}

/// Signature help for the innermost call whose `(` is still open at the cursor.
fn signature_help(text: &str, line: usize, col: usize, table: &SymbolTable) -> Option<String> {
    let before = line_prefix(text, line, col);
    let mut depth = 0usize;
    let mut paren: Option<usize> = None;
    for (i, ch) in before.char_indices().rev() {
        if ch == ')' {
            depth += 1;
        } else if ch == '(' {
            if depth == 0 {
                paren = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let p = paren?;
    let name: String = before[..p]
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        .collect::<Vec<char>>()
        .iter()
        .rev()
        .collect();
    if name.is_empty() {
        return None;
    }
    let from_catalog = builtin_rows()
        .into_iter()
        .find(|r| r[0] == name)
        .map(|r| (r[2].to_string(), r.get(3).copied().unwrap_or("builtin").to_string()));
    let (sig, doc) = match from_catalog {
        Some((s, d)) => (s, Some(d)),
        None => (table.fns.get(&name).cloned()?, None),
    };
    let params = param_names(&sig);
    let active = before[p + 1..].matches(',').count();

    let mut out = String::from(r#"{"signatures":[{"label":"#);
    out.push_str(&escape_json_str(&sig));
    if let Some(d) = doc {
        out.push_str(r#","documentation":"#);
        out.push_str(&escape_json_str(&d));
        out.push('"');
    }
    out.push_str(r#","parameters":"#);
    if params.is_empty() {
        out.push_str("[]");
    } else {
        out.push('[');
        for (idx, pn) in params.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(r#"{"label":"#);
            out.push_str(&escape_json_str(pn));
            out.push_str(r#"}"#);
        }
        out.push(']');
    }
    out.push_str(r#"}],"activeSignature":0,"activeParameter":"#);
    out.push_str(&active.to_string());
    out.push('}');
    Some(out)
}

fn line_prefix(text: &str, line: usize, col: usize) -> String {
    match text.lines().nth(line) {
        Some(l) => {
            let chars: Vec<char> = l.chars().collect();
            let end = col.min(chars.len());
            chars[..end].iter().collect()
        }
        None => String::new(),
    }
}

/// Identifier under the cursor, widened to `head.word` when the previous
/// characters form a field or variant access.
fn word_at(text: &str, line: usize, col: usize) -> Option<String> {
    let l = text.lines().nth(line)?;
    let chars: Vec<char> = l.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut pos = col.min(chars.len() - 1);
    if !is_ident(chars[pos]) {
        if pos > 0 && is_ident(chars[pos - 1]) {
            pos -= 1;
        } else {
            return None;
        }
    }
    let mut start = pos;
    while start > 0 && is_ident(chars[start - 1]) {
        start -= 1;
    }
    let mut end = pos + 1;
    while end < chars.len() && is_ident(chars[end]) {
        end += 1;
    }
    let word: String = chars[start..end].iter().collect();

    if start >= 2 && chars[start - 1] == '.' {
        let mut h = start - 2;
        while h > 0 && is_ident(chars[h - 1]) {
            h -= 1;
        }
        let head: String = chars[h..start - 1].iter().collect();
        if !head.is_empty() {
            return Some(format!("{}.{}", head, word));
        }
    }
    Some(word)
}

fn request_id(msg: &str) -> String {
    extract_json_field(msg, r#""id":"#).unwrap_or_else(|| "1".to_string())
}

/// Reads `"position":{"line":L,"character":C}` in either key order.
fn extract_position(msg: &str) -> (usize, usize) {
    let Some(idx) = msg.find(r#""position""#) else {
        return (0, 0);
    };
    let rest = &msg[idx..];
    let line = extract_json_field(rest, r#""line":"#).and_then(|v| v.parse().ok());
    let character = extract_json_field(rest, r#""character":"#).and_then(|v| v.parse().ok());
    (line.unwrap_or(0), character.unwrap_or(0))
}

fn send<W: Write>(w: &mut W, body: &str) {
    let _ = write!(w, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = w.flush();
}

fn uri_to_path(uri: &str) -> String {
    let stripped = uri.strip_prefix("file://").unwrap_or(uri);
    let decoded = stripped.replace("%20", " ");
    if cfg!(windows) {
        decoded.trim_start_matches('/').to_string()
    } else {
        decoded
    }
}

/// Escape for embedding inside a JSON string that is itself inside a Rust
/// literal: newlines become the two characters `\` `n`.
fn escape_inner(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str(r#"\\"#),
            '\n' => out.push_str(r#"\n"#),
            '\r' => out.push_str(r#"\r"#),
            '\t' => out.push_str(r#"\t"#),
            c => out.push(c),
        }
    }
    out
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    out.push_str(&escape_inner(s));
    out.push('"');
    out
}

fn extract_json_field(s: &str, key: &str) -> Option<String> {
    let idx = s.find(key)? + key.len();
    let rest = s[idx..].trim_start();
    let end = rest.find([',', '}', ']'])?;
    Some(rest[..end].trim().to_string())
}

fn extract_json_str(s: &str, key: &str) -> Option<String> {
    let idx = s.find(key)? + key.len();
    let bytes = s.as_bytes();
    let mut i = idx;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(s[idx..i].to_string());
        }
        i += 1;
    }
    None
}

fn unescape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                    out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                }
            }
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}
