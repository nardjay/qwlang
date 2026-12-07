# Changelog

## Unreleased

### Added
- **Standard library** (`std/`, embedded in the binary): `std.num` (is_even, is_odd, abs_int, max2, min2, clamp, gcd, is_prime, factorial, fib, sign, lcm), `std.text` (repeat_str, is_blank, pad_left, pad_right, reverse, count_char, index_of, is_palindrome, count_words), `std.list` (sum_of, max_of, min_of, reverse, has, index_of, take, drop, sort for int lists; reverse_str, has_str, index_of_str, sort_str for string lists); new builtins `upper` and `lower`, `std.time` (UTC: format, parse, add_days, days_between, year/month/day/hour/minute/second, weekday, is_leap, human_duration). Call as `num.is_prime(7)`. `import` accepts dotted names.
- **Date/time library** `std.time` (UTC only): `format(ts, "YYYY-MM-DD HH:mm:ss")`, `year`/`month`/`day`/`hour`/`minute`/`second`, `weekday`, `weekday_name`, `is_leap`, `human_duration`. Verified against Node.js for several timestamps.
- **Language server upgrade (`qw lsp`)**: live diagnostics on open, change, and save; hover for variables, functions, structs, enums, and builtins; completion (user functions, builtins, variables, struct fields after `.`, enum variants, keywords); signature help with active-parameter tracking.
- **Semantic symbol table**: `SymbolTable` in `src/semantic.rs`, exported from `src/lib.rs` via `check_with_symbols()`.
- **VS Code extension 1.1.0** (`editors/vscode/`, packaged as `editors/qw-language-1.1.0.vsix`): dependency-free LSP client, status bar strict/relaxed toggle, run/check/emit/build commands.
- **Windows integration**: `.qw` file association with a QW icon, "Run with QW" Explorer context menu, `run-qw.bat`, and `.vscode/tasks.json`.
- **Examples**: `examples/calculator.qw`, `examples/quickstart.qw`, `examples/dict_demo.qw`.
- **Docs**: `cheat.md` (beginner guide), `ARCHITECTURE.md`, `KNOW_ISSUE.md`, `PROJECT_STATE.md`, and an Editor Support section in `README.md`.
- **Tests**: 18 integration tests in `tests/compiler_tests.rs`, including LSP JSON-RPC checks (`cargo test --test compiler_tests`).

### Fixed
- **Import warnings**: `qw check`, `qw run`, and `qw build` now warn when a module function's bare name clashes with a function in the main file or another module (the main file's version wins for bare calls). Import cycles that don't reach the main file print a warning but still run. A cycle back into the main file is a hard error with a clear message (`src/modules.rs`, `src/lib.rs`).
- **`http_get` / `http_post` against real servers**: requests used bare line feeds (servers answered `400 Bad Request`) and the header/body split looked only for `\n\n`, so headers leaked into the returned text. Requests now use CRLF with HTTP/1.0, the body is split on `\r\n\r\n`, and chunked responses are decoded (`src/runtime.rs`).
- **Dotted imports for your own files**: `import lib.helpers` loads `lib/helpers.qw` (namespace is `helpers`). Previously it failed with "Could not find module".
- **Module variables**: `mod.var` can be read and assigned from the importing file (`mod.var = 9`). Previously "Undefined variable".
- **String interpolation with nested quotes**: `"{items["a"]}"` no longer ends the string early. Quotes inside `{...}` belong to the expression (`src/lexer.rs`, `interp_span_len`).
- **`qw build --os`**: now builds a staticlib for `x86_64-unknown-none` with `-C panic=abort` and outputs `lib<name>.a`, matching the test harness (`src/main.rs`).
- **`qw new`**: generated `Cargo.toml` now sets `edition = "2021"` (`src/cargo_bridge.rs`).
- **LSP**: `didChange` and `didSave` now republish diagnostics. Completion keeps the last good symbol table while the buffer doesn't parse. Hover prefers builtin catalogue entries. Unknown methods return `MethodNotFound`.
- **Package metadata**: `Cargo.toml` description now says v4.0.0 (was v2.0.0).

- **Dictionaries**: strict mode accepts mixed-type dicts and dot-field writes (`d.x += 1`); int keys work (`d[5]`); `dict[K, V]` annotations parse (`src/semantic.rs`, `src/codegen.rs`, `src/parser.rs`).
- **Functions and top-level variables**: a function that reads a top-level `var` now gets a clear semantic error (it used to pass the check and then fail in `rustc`). Pass the value as a parameter (`src/semantic.rs`).
- **LSP built-in catalogue**: removed entries for builtins that do not exist (`upper`, `find`, `sort`, `json_encode`, and others) and added the real ones (`json_stringify`, `os_list_dir`, `exec_output`, and others).
- **Integer division**: `/` on ints returns a decimal (`7 / 2` is `3.5`); `//` floors toward negative infinity (`-7 // 2` is `-4`) (`src/runtime.rs`).

### Known gaps
- `dict[K, V]` value types are parsed but not enforced. See `KNOW_ISSUE.md`.
- Float math built-ins (`floor`, `ceil`, `abs`, `sqrt`, `sin`, `cos`) fail to build on float literals. See `KNOW_ISSUE.md`.

## v4.0.0

### Added & Improved
- **Range expressions (`..` and `..=`)**: `for i in 0..10` and `for i in 0..=10` emit native Rust `0..10` / `0..=10` loops.
- **Constants (`const`)**: Added `const` declarations compiled to immutable Rust bindings.
- **Full Module Namespacing (`modules.rs`)**: Imported `StructDecl`, `EnumDecl`, and top-level `VarDecl`s are now prefixed with `<module>__` alongside `FnDecl`.
- **Pure-Rust HTTP (`runtime.rs`)**: `http_get` and new `http_post(url, body)` use `std::net::TcpStream` for `http://` requests without needing `curl` (HTTPS still falls back to `curl`).

## v2.1.0
- Fixed empty list codegen, return-path analysis, scoped `var_unified`, Rust keyword escaping (`qw_f_` / `QwV_`), safe `IndexAssign`, integer div/rem by zero, thread-safe `qw_try`, `spawn` capture cloning, `http_serve` body reading, `fmt.rs` block-stack, `lsp.rs` URI/JSON escaping, and `install_package` validation.
