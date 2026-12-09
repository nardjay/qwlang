pub const QW_HELPERS_RS: &str = r#"
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static QW_RNG_STATE: AtomicU64 = AtomicU64::new(0);

pub fn qw_try<F: FnOnce()>(f: F) -> Result<(), String> {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    res.map_err(|e| {
        if let Some(s) = e.downcast_ref::<String>() {
            s.clone()
        } else if let Some(s) = e.downcast_ref::<&str>() {
            (*s).to_string()
        } else {
            "Unknown runtime error".to_string()
        }
    })
}

pub fn qw_list_get<T: Clone>(list: &[T], idx: i64) -> T {
    if idx < 0 || (idx as usize) >= list.len() {
        panic!(
            "QW Runtime Error: List index {} out of bounds (len {})",
            idx,
            list.len()
        );
    }
    list[idx as usize].clone()
}

pub fn qw_list_set<T>(list: &mut [T], idx: i64, val: T) {
    if idx < 0 || (idx as usize) >= list.len() {
        panic!(
            "QW Runtime Error: List index {} out of bounds (len {})",
            idx,
            list.len()
        );
    }
    list[idx as usize] = val;
}


pub fn qw_div_i64(a: i64, b: i64) -> i64 {
    if b == 0 {
        panic!("QW Runtime Error: Division by zero");
    }
    let q = a.wrapping_div(b);
    if a.wrapping_rem(b) != 0 && ((a < 0) != (b < 0)) { q - 1 } else { q }
}

pub fn qw_rem_i64(a: i64, b: i64) -> i64 {
    if b == 0 {
        panic!("QW Runtime Error: Modulo by zero");
    }
    a.wrapping_rem(b)
}

pub fn qw_input(prompt: Option<&str>) -> String {
    if let Some(p) = prompt {
        print!("{}", p);
        let _ = io::stdout().flush();
    }
    let mut line = String::new();
    io::stdin().read_line(&mut line).expect("Failed to read input");
    line.trim_end_matches(&['\r', '\n'][..]).to_string()
}

pub fn qw_parse_f64(s: &str) -> f64 {
    s.trim()
        .parse::<f64>()
        .unwrap_or_else(|_| panic!("QW Runtime Error: Cannot convert '{}' to a number", s))
}

pub fn qw_parse_i64(s: &str) -> i64 {
    s.trim()
        .parse::<i64>()
        .unwrap_or_else(|_| panic!("QW Runtime Error: Cannot convert '{}' to an integer", s))
}

pub fn qw_read_file(path: &str) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to read '{}': {}", path, e))
}

pub fn qw_write_file(path: &str, content: &str) {
    fs::write(path, content)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to write '{}': {}", path, e));
}

pub fn qw_append_file(path: &str, content: &str) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to open '{}': {}", path, e));
    file.write_all(content.as_bytes())
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to append '{}': {}", path, e));
}

pub fn qw_file_exists(path: &str) -> bool {
    Path::new(path).exists()
}

pub fn qw_env_get(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

pub fn qw_env_set(key: &str, val: &str) {
    env::set_var(key, val);
}

pub fn qw_os_list_dir(path: &str) -> Vec<String> {
    let entries = fs::read_dir(path)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to list '{}': {}", path, e));
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect()
}

pub fn qw_os_mkdir(path: &str) {
    fs::create_dir_all(path)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to mkdir '{}': {}", path, e));
}

pub fn qw_os_remove(path: &str) {
    if Path::new(path).is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
    .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to remove '{}': {}", path, e));
}

pub fn qw_exec(cmd: &str) -> i64 {
    let status = if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", cmd]).status()
    } else {
        Command::new("sh").args(["-c", cmd]).status()
    };
    match status {
        Ok(s) => s.code().unwrap_or(1) as i64,
        Err(e) => panic!("QW Runtime Error: Failed to execute '{}': {}", cmd, e),
    }
}

pub fn qw_exec_output(cmd: &str) -> String {
    let out = if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", cmd]).output()
    } else {
        Command::new("sh").args(["-c", cmd]).output()
    };
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(e) => panic!("QW Runtime Error: Failed to execute '{}': {}", cmd, e),
    }
}

pub fn qw_args() -> Vec<String> {
    env::args().collect()
}

pub fn qw_sleep(ms: i64) {
    if ms > 0 {
        thread::sleep(Duration::from_millis(ms as u64));
    }
}

pub fn qw_time_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn qw_time_now_sec() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn qw_random_u64() -> u64 {
    let mut x = QW_RNG_STATE.load(Ordering::Relaxed);
    if x == 0 {
        x = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64)
            ^ ((std::process::id() as u64).wrapping_mul(0x9E3779B97F4A7C15));
        if x == 0 {
            x = 0xDEADBEEFCAFEBABE;
        }
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    QW_RNG_STATE.store(x, Ordering::Relaxed);
    x
}

pub fn qw_random_int(min: i64, max: i64) -> i64 {
    if max <= min {
        return min;
    }
    let span = (max as i128 - min as i128 + 1) as u128;
    let r = (qw_random_u64() as u128) % span;
    (min as i128 + r as i128) as i64
}

pub fn qw_random_float() -> f64 {
    (qw_random_u64() % 1_000_000) as f64 / 1_000_000.0
}

/// Index just past the terminating zero-length chunk (`0\r\n\r\n`), if it has
/// arrived yet. Used to know when a chunked request body is complete.
fn qw_chunked_end(raw: &[u8], from: usize) -> Option<usize> {
    if from >= raw.len() {
        return None;
    }
    raw[from..]
        .windows(5)
        .position(|w| w == b"0\r\n\r\n")
        .map(|p| from + p + 5)
}

fn qw_dechunk(mut rest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(end) = rest.windows(2).position(|w| w == b"\r\n") {
        let size_text = String::from_utf8_lossy(&rest[..end]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        rest = &rest[end + 2..];
        if size == 0 {
            break;
        }
        let take = size.min(rest.len());
        out.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
        if rest.starts_with(b"\r\n") {
            rest = &rest[2..];
        }
    }
    out
}

fn qw_http_request_raw(method: &str, url: &str, body: Option<&str>) -> String {
    if let Some(rest) = url.strip_prefix("http://") {
        let (host_port, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let addr = if host_port.contains(':') {
            host_port.to_string()
        } else {
            format!("{}:80", host_port)
        };
        let mut stream = TcpStream::connect(&addr)
            .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to connect to '{}': {}", addr, e));
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let payload = body.unwrap_or("");
        let mut req = format!("{} {} HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n", method, path, host_port);
        if body.is_some() {
            req.push_str(&format!("Content-Length: {}\r\n", payload.len()));
        }
        req.push_str("\r\n");
        req.push_str(payload);
        stream.write_all(req.as_bytes())
            .unwrap_or_else(|e| panic!("QW Runtime Error: HTTP write failed: {}", e));
        let mut resp = Vec::new();
        let _ = stream.read_to_end(&mut resp);
        let split = resp.windows(4).position(|w| w == b"\r\n\r\n").map(|i| (i, 4))
            .or_else(|| resp.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)));
        let (head_end, skip) = match split {
            Some(v) => v,
            None => return String::from_utf8_lossy(&resp).to_string(),
        };
        let head = String::from_utf8_lossy(&resp[..head_end]).to_ascii_lowercase();
        let rest = &resp[head_end + skip..];
        if head.lines().any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked")) {
            return String::from_utf8_lossy(&qw_dechunk(rest)).to_string();
        }
        return String::from_utf8_lossy(rest).to_string();
    }

    // Fallback to curl only for HTTPS when available
    let mut cmd = Command::new("curl");
    cmd.args(["-sL", "-X", method]);
    if let Some(b) = body {
        cmd.args(["-d", b]);
    }
    cmd.arg(url);
    let out = cmd.output().unwrap_or_else(|e| {
        panic!("QW Runtime Error: HTTP {} failed for '{}' (HTTPS requires curl): {}", method, url, e)
    });
    if !out.status.success() {
        panic!("QW Runtime Error: HTTP {} returned non-zero status for '{}'", method, url);
    }
    String::from_utf8_lossy(&out.stdout).to_string()
}

pub fn qw_http_get(url: &str) -> String {
    qw_http_request_raw("GET", url, None)
}

pub fn qw_http_post(url: &str, body: &str) -> String {
    qw_http_request_raw("POST", url, Some(body))
}

pub fn qw_http_serve<F: Fn(String, String) -> String>(port: i64, handler: F) {
    qw_http_serve_loop(port, |m, p, _b| handler(m, p));
}

pub fn qw_http_serve_body<F: Fn(String, String, String) -> String>(port: i64, handler: F) {
    qw_http_serve_loop(port, handler);
}

fn qw_http_serve_loop<F: Fn(String, String, String) -> String>(port: i64, handler: F) {
    let addr = format!("127.0.0.1:{}", port);
    let listener = TcpListener::bind(&addr)
        .unwrap_or_else(|e| panic!("QW Runtime Error: Failed to bind {}: {}", addr, e));
    for stream in listener.incoming().flatten() {
        let mut s = stream;
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let mut raw = Vec::new();
        let mut buf = [0u8; 2048];
        let mut header_end = None;
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                break;
            }
            if raw.len() > 65536 {
                break;
            }
        }
        let head_end = header_end.unwrap_or(raw.len());
        let req_head = String::from_utf8_lossy(&raw[..head_end]).to_string();
        let mut content_len: usize = 0;
        let mut chunked = false;
        for line in req_head.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let name = k.trim().to_ascii_lowercase();
                if name == "content-length" {
                    content_len = v.trim().parse().unwrap_or(0);
                } else if name == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            }
        }
        let mut first_line = req_head.lines().next().unwrap_or("GET / HTTP/1.1").split_whitespace();
        let method = first_line.next().unwrap_or("GET").to_string();
        let path = first_line.next().unwrap_or("/").to_string();
        let req_body = if chunked {
            // Chunked requests have no Content-Length: keep reading until the
            // zero-length terminating chunk arrives, then decode the framing.
            let mut stop = qw_chunked_end(&raw, head_end);
            while stop.is_none() && raw.len() < 1_048_576 {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        raw.extend_from_slice(&buf[..n]);
                        stop = qw_chunked_end(&raw, head_end);
                    }
                }
            }
            let stop = stop.unwrap_or(raw.len()).max(head_end);
            String::from_utf8_lossy(&qw_dechunk(&raw[head_end..stop])).to_string()
        } else {
            while raw.len() < head_end + content_len && raw.len() < 1_048_576 {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let content = raw[head_end.min(raw.len())..(head_end + content_len).min(raw.len())].to_vec();
            String::from_utf8_lossy(&content).to_string()
        };
        let body = handler(method, path, req_body);
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = s.write_all(resp.as_bytes());
    }
}

pub fn qw_substr(s: &str, start: i64, len: i64) -> String {
    if start < 0 || len <= 0 {
        return String::new();
    }
    s.chars().skip(start as usize).take(len as usize).collect()
}
"#;

pub const QW_DYN_RUNTIME_RS: &str = r#"
use std::collections::HashMap;
use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Rem, Sub};

#[derive(Debug, Clone)]
pub enum QwValue {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
    List(Vec<QwValue>),
    Dict(HashMap<String, QwValue>),
}

impl From<i64> for QwValue {
    fn from(v: i64) -> Self { QwValue::Int(v) }
}
impl From<f64> for QwValue {
    fn from(v: f64) -> Self { QwValue::Float(v) }
}
impl From<String> for QwValue {
    fn from(v: String) -> Self { QwValue::Str(v) }
}
impl From<bool> for QwValue {
    fn from(v: bool) -> Self { QwValue::Bool(v) }
}

fn qw_json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl QwValue {
    pub fn is_truthy(&self) -> bool {
        match self {
            QwValue::Bool(b) => *b,
            QwValue::Null => false,
            QwValue::Int(n) => *n != 0,
            QwValue::Float(f) => *f != 0.0,
            QwValue::Str(s) => !s.is_empty(),
            QwValue::List(l) => !l.is_empty(),
            QwValue::Dict(d) => !d.is_empty(),
        }
    }

    pub fn as_repeat_count(&self) -> usize {
        match self {
            QwValue::Int(n) if *n >= 0 => *n as usize,
            QwValue::Float(f) if *f >= 0.0 => *f as usize,
            _ => panic!("QW Runtime Error: 'repeat' count must be non-negative"),
        }
    }

    pub fn into_iter_vec(&self) -> Vec<QwValue> {
        match self {
            QwValue::List(items) => items.clone(),
            QwValue::Str(s) => s.chars().map(|c| QwValue::Str(c.to_string())).collect(),
            QwValue::Dict(d) => d.keys().cloned().map(QwValue::Str).collect(),
            _ => panic!("QW Runtime Error: Cannot iterate over non-collection value"),
        }
    }

    pub fn index_get(&self, idx: &QwValue) -> QwValue {
        match (self, idx) {
            (QwValue::List(items), QwValue::Int(i)) => {
                if *i < 0 || (*i as usize) >= items.len() {
                    panic!("QW Runtime Error: List index {} out of bounds (len {})", i, items.len());
                }
                items[*i as usize].clone()
            }
            (QwValue::Str(s), QwValue::Int(i)) => {
                let chars: Vec<char> = s.chars().collect();
                if *i < 0 || (*i as usize) >= chars.len() {
                    panic!("QW Runtime Error: String index {} out of bounds (len {})", i, chars.len());
                }
                QwValue::Str(chars[*i as usize].to_string())
            }
            (QwValue::Dict(d), QwValue::Str(k)) => d.get(k).cloned().unwrap_or(QwValue::Null),
            _ => panic!("QW Runtime Error: Invalid index operation"),
        }
    }

    pub fn index_set(&mut self, idx: &QwValue, val: QwValue) {
        match (self, idx) {
            (QwValue::List(items), QwValue::Int(i)) => {
                if *i < 0 || (*i as usize) >= items.len() {
                    panic!("QW Runtime Error: List index {} out of bounds (len {})", i, items.len());
                }
                items[*i as usize] = val;
            }
            (QwValue::Dict(d), QwValue::Str(k)) => {
                d.insert(k.clone(), val);
            }
            _ => panic!("QW Runtime Error: Invalid indexed assignment"),
        }
    }

    pub fn cmp_lt(&self, other: &QwValue) -> bool {
        match (self, other) {
            (QwValue::Int(a), QwValue::Int(b)) => a < b,
            (QwValue::Float(a), QwValue::Float(b)) => a < b,
            (QwValue::Int(a), QwValue::Float(b)) => (*a as f64) < *b,
            (QwValue::Float(a), QwValue::Int(b)) => *a < (*b as f64),
            (QwValue::Str(a), QwValue::Str(b)) => a < b,
            _ => panic!("QW Runtime Error: Cannot compare values"),
        }
    }

    pub fn to_json(&self) -> String {
        match self {
            QwValue::Int(n) => n.to_string(),
            QwValue::Float(f) => f.to_string(),
            QwValue::Bool(b) => b.to_string(),
            QwValue::Null => "null".to_string(),
            QwValue::Str(s) => qw_json_escape(s),
            QwValue::List(items) => {
                let inner: Vec<String> = items.iter().map(|i| i.to_json()).collect();
                format!("[{}]", inner.join(","))
            }
            QwValue::Dict(map) => {
                let inner: Vec<String> = map
                    .iter()
                    .map(|(k, v)| format!("{}:{}", qw_json_escape(k), v.to_json()))
                    .collect();
                format!("{{{}}}", inner.join(","))
            }
        }
    }
}

pub fn qw_json_parse(s: &str) -> QwValue {
    let chars: Vec<char> = s.chars().collect();
    let mut pos = 0;

    fn skip_ws(c: &[char], p: &mut usize) {
        while *p < c.len() && c[*p].is_whitespace() { *p += 1; }
    }

    fn parse_str(c: &[char], p: &mut usize) -> String {
        if *p >= c.len() || c[*p] != '"' {
            panic!("QW Runtime Error: Invalid JSON string");
        }
        *p += 1;
        let mut out = String::new();
        while *p < c.len() && c[*p] != '"' {
            if c[*p] == '\\' {
                *p += 1;
                if *p >= c.len() {
                    panic!("QW Runtime Error: Unterminated JSON escape");
                }
                match c[*p] {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\x08'),
                    'f' => out.push('\x0c'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        if *p + 4 >= c.len() {
                            panic!("QW Runtime Error: Invalid \\u escape in JSON");
                        }
                        let hex: String = c[*p + 1..*p + 5].iter().collect();
                        let code = u32::from_str_radix(&hex, 16)
                            .unwrap_or_else(|_| panic!("QW Runtime Error: Invalid hex '{}' in JSON", hex));
                        let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                        out.push(ch);
                        *p += 4;
                    }
                    other => panic!("QW Runtime Error: Invalid JSON escape '\\{}'", other),
                }
            } else {
                out.push(c[*p]);
            }
            *p += 1;
        }
        if *p >= c.len() {
            panic!("QW Runtime Error: Unterminated JSON string");
        }
        *p += 1;
        out
    }

    fn parse_val(c: &[char], p: &mut usize) -> QwValue {
        skip_ws(c, p);
        if *p >= c.len() {
            panic!("QW Runtime Error: Unexpected end of JSON input");
        }
        match c[*p] {
            '"' => QwValue::Str(parse_str(c, p)),
            '{' => {
                *p += 1;
                let mut map = HashMap::new();
                skip_ws(c, p);
                while *p < c.len() && c[*p] != '}' {
                    skip_ws(c, p);
                    let k = parse_str(c, p);
                    skip_ws(c, p);
                    if *p >= c.len() || c[*p] != ':' {
                        panic!("QW Runtime Error: Expected ':' in JSON object");
                    }
                    *p += 1;
                    let v = parse_val(c, p);
                    map.insert(k, v);
                    skip_ws(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                    } else {
                        break;
                    }
                }
                if *p >= c.len() || c[*p] != '}' {
                    panic!("QW Runtime Error: Expected '}}' in JSON object");
                }
                *p += 1;
                QwValue::Dict(map)
            }
            '[' => {
                *p += 1;
                let mut list = Vec::new();
                skip_ws(c, p);
                while *p < c.len() && c[*p] != ']' {
                    list.push(parse_val(c, p));
                    skip_ws(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                    } else {
                        break;
                    }
                }
                if *p >= c.len() || c[*p] != ']' {
                    panic!("QW Runtime Error: Expected ']' in JSON array");
                }
                *p += 1;
                QwValue::List(list)
            }
            't' if c[*p..].starts_with(&['t', 'r', 'u', 'e']) => {
                *p += 4;
                QwValue::Bool(true)
            }
            'f' if c[*p..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
                *p += 5;
                QwValue::Bool(false)
            }
            'n' if c[*p..].starts_with(&['n', 'u', 'l', 'l']) => {
                *p += 4;
                QwValue::Null
            }
            ch if ch.is_ascii_digit() || ch == '-' => {
                let start = *p;
                while *p < c.len() && (c[*p].is_ascii_digit() || matches!(c[*p], '-' | '+' | '.' | 'e' | 'E')) {
                    *p += 1;
                }
                let num: String = c[start..*p].iter().collect();
                if num.contains('.') || num.contains('e') || num.contains('E') {
                    let f = num.parse::<f64>().unwrap_or_else(|_| panic!("QW Runtime Error: Invalid JSON number '{}'", num));
                    QwValue::Float(f)
                } else {
                    let n = num.parse::<i64>().unwrap_or_else(|_| panic!("QW Runtime Error: Invalid JSON integer '{}'", num));
                    QwValue::Int(n)
                }
            }
            other => panic!("QW Runtime Error: Unexpected character '{}' in JSON", other),
        }
    }

    let val = parse_val(&chars, &mut pos);
    skip_ws(&chars, &mut pos);
    if pos < chars.len() {
        panic!("QW Runtime Error: Trailing characters in JSON");
    }
    val
}

impl PartialEq for QwValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (QwValue::Int(a), QwValue::Int(b)) => a == b,
            (QwValue::Float(a), QwValue::Float(b)) => a == b,
            (QwValue::Int(a), QwValue::Float(b)) => (*a as f64) == *b,
            (QwValue::Float(a), QwValue::Int(b)) => *a == (*b as f64),
            (QwValue::Str(a), QwValue::Str(b)) => a == b,
            (QwValue::Bool(a), QwValue::Bool(b)) => a == b,
            (QwValue::Null, QwValue::Null) => true,
            (QwValue::List(a), QwValue::List(b)) => a == b,
            (QwValue::Dict(a), QwValue::Dict(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for QwValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QwValue::Int(n) => write!(f, "{}", n),
            QwValue::Float(fl) => write!(f, "{}", fl),
            QwValue::Str(s) => write!(f, "{}", s),
            QwValue::Bool(b) => write!(f, "{}", b),
            QwValue::Null => write!(f, "null"),
            QwValue::List(items) => write!(f, "{:?}", items),
            QwValue::Dict(map) => write!(f, "{:?}", map),
        }
    }
}

impl Add for QwValue {
    type Output = QwValue;
    fn add(self, rhs: QwValue) -> QwValue {
        match (self, rhs) {
            (QwValue::Int(a), QwValue::Int(b)) => QwValue::Int(a + b),
            (QwValue::Float(a), QwValue::Float(b)) => QwValue::Float(a + b),
            (QwValue::Int(a), QwValue::Float(b)) => QwValue::Float(a as f64 + b),
            (QwValue::Float(a), QwValue::Int(b)) => QwValue::Float(a + b as f64),
            (QwValue::Str(a), b) => QwValue::Str(format!("{}{}", a, b)),
            (a, QwValue::Str(b)) => QwValue::Str(format!("{}{}", a, b)),
            _ => panic!("QW Runtime Error: Invalid '+' operation"),
        }
    }
}

impl Sub for QwValue {
    type Output = QwValue;
    fn sub(self, rhs: QwValue) -> QwValue {
        match (self, rhs) {
            (QwValue::Int(a), QwValue::Int(b)) => QwValue::Int(a - b),
            (QwValue::Float(a), QwValue::Float(b)) => QwValue::Float(a - b),
            (QwValue::Int(a), QwValue::Float(b)) => QwValue::Float(a as f64 - b),
            (QwValue::Float(a), QwValue::Int(b)) => QwValue::Float(a - b as f64),
            _ => panic!("QW Runtime Error: Invalid '-' operation"),
        }
    }
}

impl Mul for QwValue {
    type Output = QwValue;
    fn mul(self, rhs: QwValue) -> QwValue {
        match (self, rhs) {
            (QwValue::Int(a), QwValue::Int(b)) => QwValue::Int(a * b),
            (QwValue::Float(a), QwValue::Float(b)) => QwValue::Float(a * b),
            (QwValue::Int(a), QwValue::Float(b)) => QwValue::Float(a as f64 * b),
            (QwValue::Float(a), QwValue::Int(b)) => QwValue::Float(a * b as f64),
            _ => panic!("QW Runtime Error: Invalid '*' operation"),
        }
    }
}

impl Div for QwValue {
    type Output = QwValue;
    fn div(self, rhs: QwValue) -> QwValue {
        match (self, rhs) {
            (QwValue::Int(a), QwValue::Int(b)) => {
                if b == 0 { panic!("QW Runtime Error: Division by zero"); }
                QwValue::Float(a as f64 / b as f64)
            }
            (QwValue::Float(a), QwValue::Float(b)) => {
                if b == 0.0 { panic!("QW Runtime Error: Division by zero"); }
                QwValue::Float(a / b)
            }
            (QwValue::Int(a), QwValue::Float(b)) => {
                if b == 0.0 { panic!("QW Runtime Error: Division by zero"); }
                QwValue::Float(a as f64 / b)
            }
            (QwValue::Float(a), QwValue::Int(b)) => {
                if b == 0 { panic!("QW Runtime Error: Division by zero"); }
                QwValue::Float(a / b as f64)
            }
            _ => panic!("QW Runtime Error: Invalid '/' operation"),
        }
    }
}

impl Rem for QwValue {
    type Output = QwValue;
    fn rem(self, rhs: QwValue) -> QwValue {
        match (self, rhs) {
            (QwValue::Int(a), QwValue::Int(b)) => {
                if b == 0 { panic!("QW Runtime Error: Modulo by zero"); }
                QwValue::Int(a % b)
            }
            _ => panic!("QW Runtime Error: '%' requires integer operands"),
        }
    }
}

impl Neg for QwValue {
    type Output = QwValue;
    fn neg(self) -> QwValue {
        match self {
            QwValue::Int(n) => QwValue::Int(-n),
            QwValue::Float(f) => QwValue::Float(-f),
            _ => panic!("QW Runtime Error: Cannot negate non-numeric value"),
        }
    }
}
"#;

/// Freestanding (`no_std`) runtime used by `qw --os` / `qw build --os`.
///
/// Provides a panic handler, a serial (COM1) UART for output, and the small
/// set of pure helpers the generated kernel code needs. It intentionally does
/// NOT pull in `std` — no filesystem, networking, threads, or stdin.
pub const QW_KERNEL_HELPERS_RS: &str = r#"
use core::fmt::{self, Write};

// Limine boot protocol requests. The bootloader scans these sections for its
// magic tags; without them the kernel is an ELF it will refuse to load.
// Generated code may add more requests in later OS stages.
#[used]
#[link_section = ".limine_requests_start"]
static LIMINE_REQUESTS_START: [u64; 4] = [
    0xf6b8f4b39de7d1ae,
    0xfab91a6940fcb9cf,
    0x785c6ed015d3e316,
    0x181e920a7852b9d9,
];

#[used]
#[link_section = ".limine_requests"]
static LIMINE_BASE_REVISION: [u64; 3] = [
    0xf9562b2d5c95a6c8,
    0x6a7b384944536bdc,
    3,
];

#[used]
#[link_section = ".limine_requests_end"]
static LIMINE_REQUESTS_END: [u64; 2] = [
    0xadc0e0531bb10d03,
    0x9572709f31764c62,
];

/// Formats into a fixed stack buffer (no heap, no allocator required).
struct StackBuf<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> Write for StackBuf<'a> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let avail = self.buf.len().saturating_sub(self.pos);
        let n = avail.min(bytes.len());
        self.buf[self.pos..self.pos + n].copy_from_slice(&bytes[..n]);
        self.pos += n;
        Ok(())
    }
}

pub fn qw_kernel_fmt(args: fmt::Arguments) {
    let mut buf = [0u8; 1024];
    let pos = {
        let mut w = StackBuf { buf: &mut buf, pos: 0 };
        let _ = fmt::write(&mut w, args);
        w.pos
    };
    let s = core::str::from_utf8(&buf[..pos]).unwrap_or("");
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "{}", s);
}

#[panic_handler]
fn qw_panic(info: &core::panic::PanicInfo) -> ! {
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "KERNEL PANIC: {}\r\n", info);
    loop {
        unsafe {
            core::arch::asm!("cli", "hlt", options(nomem, nostack));
        }
    }
}

/// Minimal x86_64 serial port (COM1, 0x3F8) driver.
pub struct Uart {
    base: u16,
}

impl Uart {
    pub const fn new() -> Self {
        Uart { base: 0x3F8 }
    }

    #[inline]
    fn read_reg(&self, offset: u16) -> u8 {
        unsafe { core::ptr::read_volatile((self.base as usize + offset as usize) as *const u8) }
    }

    #[inline]
    fn write_reg(&self, offset: u16, value: u8) {
        unsafe {
            core::ptr::write_volatile((self.base as usize + offset as usize) as *mut u8, value)
        }
    }

    pub fn init(&mut self) {
        self.write_reg(1, 0x00); // disable interrupts
        self.write_reg(3, 0x80); // enable DLAB
        self.write_reg(0, 0x03); // divisor low
        self.write_reg(1, 0x00); // divisor high
        self.write_reg(3, 0x03); // 8N1
        self.write_reg(2, 0xC7); // enable FIFO
        self.write_reg(4, 0x0B); // RTS/DSR set
    }

    pub fn write_byte(&mut self, byte: u8) {
        while self.read_reg(5) & 0x20 == 0 {}
        self.write_reg(0, byte);
    }
}

impl Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            self.write_byte(b);
        }
        Ok(())
    }
}

/// Parks the CPU after `_start` returns: `hlt` waits for an event instead of
/// burning a core in a spin loop that no scheduler can take back.
pub fn qw_kernel_idle() -> ! {
    loop {
        unsafe {
            core::arch::asm!("hlt", options(nomem, nostack));
        }
    }
}

pub fn qw_kernel_print(s: &str) {
    let mut uart = Uart::new();
    uart.init();
    let _ = write!(uart, "{}", s);
}

pub fn qw_list_get<T: Clone>(list: &[T], idx: i64) -> T {
    if idx < 0 || (idx as usize) >= list.len() {
        panic!(
            "QW Runtime Error: List index {} out of bounds (len {})",
            idx,
            list.len()
        );
    }
    list[idx as usize].clone()
}

pub fn qw_list_set<T>(list: &mut [T], idx: i64, val: T) {
    if idx < 0 || (idx as usize) >= list.len() {
        panic!(
            "QW Runtime Error: List index {} out of bounds (len {})",
            idx,
            list.len()
        );
    }
    list[idx as usize] = val;
}

pub fn qw_div_i64(a: i64, b: i64) -> i64 {
    if b == 0 {
        panic!("QW Runtime Error: Division by zero");
    }
    let q = a.wrapping_div(b);
    if a.wrapping_rem(b) != 0 && ((a < 0) != (b < 0)) { q - 1 } else { q }
}

pub fn qw_rem_i64(a: i64, b: i64) -> i64 {
    if b == 0 {
        panic!("QW Runtime Error: Modulo by zero");
    }
    a.wrapping_rem(b)
}

pub fn qw_parse_f64(s: &str) -> f64 {
    s.trim()
        .parse::<f64>()
        .unwrap_or_else(|_| panic!("QW Runtime Error: Cannot convert '{}' to a number", s))
}

pub fn qw_parse_i64(s: &str) -> i64 {
    s.trim()
        .parse::<i64>()
        .unwrap_or_else(|_| panic!("QW Runtime Error: Cannot convert '{}' to an integer", s))
}
"#;

pub const QW_GUI_RUNTIME_RS: &str = r#"
use macroquad::prelude::*;

pub async fn qw_gui_window<F: FnMut()>(width: i64, height: i64, mut draw: F) {
    if width <= 0 || height <= 0 {
        panic!("QW GUI Error: window width and height must be positive");
    }
    request_new_screen_size(width as f32, height as f32);
    loop {
        clear_background(WHITE);
        draw();
        next_frame().await;
    }
}

pub fn qw_gui_text(text: &str, x: i64, y: i64, size: i64) {
    draw_text(text, x as f32, y as f32, size.max(1) as f32, BLACK);
}

pub fn qw_gui_button(label: &str, x: i64, y: i64, width: i64, height: i64) -> bool {
    let (mouse_x, mouse_y) = mouse_position();
    let (x, y, width, height) = (x as f32, y as f32, width as f32, height as f32);
    let hovered = mouse_x >= x
        && mouse_x <= x + width
        && mouse_y >= y
        && mouse_y <= y + height;
    draw_rectangle(
        x,
        y,
        width,
        height,
        if hovered { LIGHTGRAY } else { GRAY },
    );
    draw_text(label, x + 12.0, y + height / 2.0 + 7.0, 20.0, BLACK);
    hovered && is_mouse_button_pressed(MouseButton::Left)
}
"#;
