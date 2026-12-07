# Known Issues

Status as of QW v4.0.0 (unreleased changes included). Each item lists the symptom, a workaround
where one exists, and where the fix would go.

## Dictionaries

### 1. Strict mode rejects dicts with mixed value types
- **Symptom**: `qw check --strict` on `var d = {"a": 1, "b": "x"}` reports
  `Strict mode violation: dynamic 'QwValue' fallback was triggered`. Homogeneous dicts such as
  `{"a": 1, "b": 2}` pass strict mode.
- **Workaround**: keep dict values one type, or use relaxed mode (`qw run file.qw`).
- **Why**: dicts are `HashMap<String, QwValue>`, so reading a value yields a dynamic `QwValue`.
  The real fix is typed dict values (`dict[str, int]`).

### 2. Dict type annotation does not parse
- **Symptom**: `var d: dict[str, int] = {}` gives a parser error, `Expected '=' after variable name`.
- **Workaround**: drop the annotation: `var d = {}`.
- **Where**: `parse_type_name` in `src/parser.rs`.

### 3. Dict keys must be strings
- `d["a"]` and `var k = "a"` then `d[k]` work. `d[5]` (non-string key) is not supported.

### 4. Dict behaviour
- Verified: literal and variable string keys, `d.score` dot access, `d["x"] = v` writes, `d.newkey = v`,
  `len(d)`, and `"{d["a"]}"` interpolation.

## Syntax

### 5. `elsif` gives a misleading error
- **Symptom**: `elsif` gives a generic parser error (`Expected end of statement`) that doesn't
  mention the keyword. The language uses two words, `else if`, with a single shared `end`.
- **Workaround**: write `else if`.
- **Fix**: add a parser hint for `elsif` in `src/parser.rs`.

### 6. Closures need explicit function types
- Closures need explicit function types. Declare them as `-> fn(T) -> R` (see `cheat.md`).
  Inferred closure types were not tested.

### 7. Nested string interpolation edge cases
- Quotes inside `{...}` are handled. A quote directly after `{` still closes the string, so
  write `"{" + x + "}"` for a literal brace. An unclosed `{` is kept as literal text.

## OS / freestanding mode (`--os`)

### 8. Only Stage 0 exists
- `qw build --os` and `qw emit --os` produce a `no_std` staticlib with a COM1 serial driver.
  Stages 1-3 in `OS_ROADMAP.md` are not implemented: no raw pointers, volatile I/O, allocator,
  interrupts, VGA, generics, or atomics.
- **Note**: the test suite compiles the `--os` output as a staticlib, but nothing has been booted
  in QEMU or on hardware.

### 9. `--os` needs the bare-metal target
- The `x86_64-unknown-none` Rust target must be installed (`rustup target add x86_64-unknown-none`).
  Without it the build fails.

## Language server and editor

### 10. Windows pipe testing is unreliable
- Driving `qw lsp` by hand over pipes from a script was unreliable on Windows.
- **Workaround**: use the Rust test harness (`cargo test --test compiler_tests`) or
  `node scripts/test-lsp-client.js` with `QW_EXE` set.

### 11. LSP feature gaps
- No go-to-definition, find references, rename, formatting, or code actions.
- Text sync is full-document on every change, which is fine for small files but not large ones.
- Signature help for user functions shows no doc comments.

### 12. Stale extension folders
- `%USERPROFILE%\.vscode\extensions\qw.qw-language-1.0.0` and `1.0.1` are still installed next to
  `1.1.0`. VS Code loads the newest, but the old folders can be deleted.

### 13. Running `qw.exe` locks the file
- Replacing `%USERPROFILE%\.cargo\bin\qw.exe` can fail while a `qw` process (often the LSP
  started by VS Code) is still running. Stop it first (`taskkill /IM qw.exe /F`) or restart VS Code.

## Environment

### 14. Two different `qw` programs on this machine
- `%USERPROFILE%\.cargo\bin\qw.exe` is QW 4.0.0 (this project).
- `%USERPROFILE%\AppData\Local\Programs\qw\qw.exe` is an older, unrelated `qw` 0.8.5. Remove it
  from PATH or delete it. Keep `.cargo\bin` first.
- The `Desktop\qw` PATH entry is dead and should be removed.

### 15. Toolchain is GNU, not MSVC
- The Rust toolchain is `stable-x86_64-pc-windows-gnu`. MSVC is not installed because the VS
  Build Tools C++ workload was unavailable. The GNU toolchain ships its own linker, so builds
  work, but this must be kept in mind when copying build instructions from other projects.

### 16. HTTPS needs `curl`
- `http_get` and `http_post` use pure-Rust TCP for `http://`. `https://` shells out to `curl`,
  which must be on PATH.

### 17. Memory on 7 GB machines
- VS Code needed a pagefile to avoid renderer OOM. The pagefile is now `C:\pagefile.sys`
  4096 MB / 12288 MB. Don't disable it again.
