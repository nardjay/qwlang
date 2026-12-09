# Changelog

## v4.6.0

### Changed
- **Strict typing is now the default.** `qw run`, `qw build`, `qw check` and `qw emit` reject any
  dynamic (`QwValue`) fallback unless `--relaxed` (alias `--no-strict`) is passed. `--strict` is
  still accepted and does nothing, so existing scripts and editor tasks keep working, and
  `qw lsp` matches the CLI by defaulting to strict.

### Fixed
- **Integer overflow wrapped silently.** `4611686018427387904 * 2` produced a negative number.
  `+`, `-`, `*` and unary `-` on `int` now report `QW Runtime Error: integer overflow: A * B`,
  including `int` arithmetic on values that came from a `dict` or `json_parse`.
- **Division by zero returned `inf` / `NaN`.** `/`, `//` and `%` by zero are now
  `QW Runtime Error: Division by zero` (or `Modulo by zero`).
- **Dictionary keys collided.** `d[5]` and `d["5"]` were the same entry, so an `int` key silently
  overwrote a `str` key. Keys are now type-tagged: `s:`, `i:`, `f:`, `b:`, `n:`. An integral
  float (`1.0`) still shares a slot with `1`.
- **Reading a dict field returned `null`.** `d.score` looked up the raw key while writes inserted a
  tagged one, so `d.score` and `d["score"]` disagreed.
- **Runtime errors leaked Rust panic output.** A QW run-time error printed the Rust panic banner
  and a backtrace before the message. It is now a single `QW Runtime Error: ...` line, and
  `try` / `catch` still catches it.
- **`var d: Dict = {}` gave a baffling error** (`expected 'Dict', got 'dict'`). A capitalised
  `Dict`/`List`/`String` is not a built-in type name and was silently read as a struct name. It
  now reports `Unknown type 'Dict'. Did you mean 'dict'?`.
- **Iterating a dict was rejected in strict mode.** `for k in d` triggered the dynamic-fallback
  error even though nothing fell back; dict keys are dynamic by design and now stay allowed.

### Added
- Tests for dict key types, dict iteration, overflow, divide-by-zero and the strict default
  (`tests/compiler_tests.rs`).
## v4.5.0

### Added
- **Strict mode now checks call arguments.** `f("s")` against `fn f(x: int)` was accepted by
  `qw check --strict` and only failed later inside rustc, after a full rebuild. It now reports
  `Function 'f' argument 1 expects 'int', got 'str'`, for user functions and imported module
  functions alike (`num.is_even("x")`). Element types of `list[...]` and `dict[str, V]` parameters
  are checked; a bare `list`/`dict` parameter still accepts anything, `int` widens to `float`, and
  relaxed mode is unchanged.

### Removed
- **The experimental `--os` / bare-metal kernel mode is gone** (`qw build --os`,
  `qw emit --os`, `src/os.rs`, `QW_KERNEL_HELPERS_RS`, the `os` codegen path,
  `templates/kernel/`, `examples/kernel*.qw`, `OS_ROADMAP.md`). It produced a `no_std` ELF that
  had never been booted, and keeping it alive meant a parallel codegen path, a second runtime blob
  and a kernel-only enum formatter for every feature touched since. Everything is recoverable from
  the `v4.4.0` tag.

## v4.4.0

### Added
- **Shared Cargo dependency cache for `qw.toml` projects**: dependencies (Macroquad and friends)
  now compile into one machine-wide target directory instead of one per project, so the second GUI
  project builds in ~15 s rather than re-running the ~80 s dependency build. `QW_CARGO_TARGET_DIR`
  overrides the location; `QW_CARGO_TARGET_DIR=local` restores the old per-project directory.
- **Typed constants**: `const MAX: int = 100`. The annotation is enforced in strict mode (`Strict type mismatch for constant 'X'`) and an `int` value widens for `float`, like `var`.
- **`std.ui`** is embedded in the compiler, so `import std.ui` works from any directory (it previously resolved only inside this checkout). The wrapper only defines `text`, `heading`, and `button`; `ui.window` is a compiler-resolved builtin (top level only, string-literal title) — documented in a header comment in `std/ui.qw`.
- **Kernel: Limine boot protocol requests** (`.limine_requests_start`, base revision, `.limine_requests_end`) are emitted into `--os` output, so `qw build --os` links an image a bootloader can actually read. Verified: the built `kernel.elf` puts a 72-byte `.limine_requests` at the 1 MiB load address.
- **Kernel: `hlt` idle loop** (`qw_kernel_idle`) and a `cli`/`hlt` panic loop instead of spinning cores.

### Fixed
- **Imported module globals (M5)**: a module-level `const` is now namespaced like a `var`, and a module's own bare references to its `var`/`const` globals (`const LIMIT = BASE + 1`) are rewritten to the namespaced name. Names shadowed by a parameter or local binding are left alone.
- `const` holding a closure no longer emits an illegal `impl Fn` type annotation; inference carries it, as with `var`.
- **`http_serve`/`http_serve_body` (M4)**: request bodies sent with `Transfer-Encoding: chunked` are now decoded (previously the handler saw an empty body; only `Content-Length` worked).
- Interpolation scanning handles immediate, escaped, and backtick-delimited nested strings.
- LSP messages are parsed as JSON values instead of locating protocol fields with substring searches; malformed JSON gets a parse error response.

### Testing
- `cargo test --test compiler_tests`: 38 passed, 0 failed (was 31/5). New: `test_consts_reference_module_globals`, `test_const_type_annotation_is_checked`.
- `test_lsp_hover_completion_and_diagnostics` sent its document text with raw newlines inside a JSON string, which is invalid JSON, so the server correctly answered `-32700` and the test could not observe diagnostics. The fixture now escapes the text.

## v4.3.0

### Added
- `http_serve_body(port, fn(method, path, body) -> str)`: the handler receives the request body (M4). `http_serve` is unchanged.

### Documentation
- `BUGS_AND_IMPROVEMENTS.md` has a status table mapping each finding to its fix.

## v4.2.0

### Changed
- `dict[str, V]` now enforces `V` on literals and `d[k] = v` writes. Code that stored other types in a typed dict will now fail to compile.

### Fixed
- Dict value types: `dict[str, int]` rejects wrong literal values and wrong `d[k] = v` writes (D6).
- Untyped closure parameters (`fn(x)`) now give a clear error instead of a rustc E0282 failure (N2).
- LSP keeps the previous symbols only while a file is broken; a valid empty file clears them (D4).
- `qw new` name validation is listed as D5 (covered by C1).

## v4.1.0

### Added
- **`private fn`** in a module: `util.helper()` from another file and bare `helper()` both fail with a clear error; the module can still call its own private functions. Regression test `test_private_module_fn_is_hidden_from_importers`.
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
- **`qw new` overwrote projects**: refuses to write into a folder that already has `main.qw` or `qw.toml`, and rejects names that are not one plain folder name (`../x`, `x"y`). Name rules are in `validate_project_name` (`src/cargo_bridge.rs`).
- **LSP UTF-16 columns**: positions from the editor are converted from UTF-16 code units, and diagnostics are reported in UTF-16, so emoji and other non-BMP characters no longer shift hover, completion, or error ranges (`src/lsp.rs`).
- **LSP string request ids**: an `id` such as `"a,b"` is read up to its closing quote instead of being cut at the comma (`src/lsp.rs`).
- **Imported structs and enums**: `shapes.Pt` works as a type, in struct literals (`shapes.Pt { x: 1 }`), and in `shapes.Color.Red` / `case` patterns. Module types are namespaced internally (`shapes__Pt`) (`src/parser.rs`, `src/modules.rs`).
- **Float math on literals**: `floor(2.7)`, `ceil`, `abs`, `sqrt`, `sin`, `cos` now build (`src/codegen.rs`).
- **Untyped `list` parameters**: `fn f(xs: list)` now builds; typed list arguments are converted at the call site (`src/codegen.rs`, `src/semantic.rs`).
- **Signature help**: commas inside nested calls or literals no longer move the active parameter (`src/lsp.rs`).
- **URI decoding**: every `%XX` escape is decoded, not only `%20` (`src/lsp.rs`).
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
