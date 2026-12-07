# Known Issues

Status as of QW v4.0.0 (unreleased changes included). Each item lists the symptom, a workaround
where one exists, and where the fix would go.

## Dictionaries

### 1. Strict mode with mixed-type dicts (fixed)
- `var d = {"a": 1, "b": "x", "c": true}` now passes `qw check --strict`. Reads, writes, `d.key`, and
  `len(d)` work in strict mode. Values are stored as `QwValue`, so you must handle a value's type yourself.

### 2. Dict type annotation parses but is not enforced
- `var d: dict[str, int] = {"a": "x"}` parses and passes `--strict`, but `"x"` is not rejected.
  Only the syntax is accepted.

### 3. Integer dict keys (fixed)
- `d[5] = "five"` and `d[5]` work. Int keys are stored as decimal text, so `d[5]` and `d["5"]` are the same entry.

### 4. Dict behaviour
- Verified: string and int keys (literal and variable), `d.score` dot access, `d["x"] = v`, `d.newkey = v`,
  `d.score += 5`, `len(d)`, and `"{d["a"]}"` interpolation.

## Syntax

### 5. `elsif` (fixed)
- `elsif` is an alias for `else if`. The lexer rewrites it (`src/lexer.rs`), so `if / elsif / else / end` works.

### 6a. Functions cannot read top-level variables (fixed)
- Functions only see their own parameters and locals. Reading a top-level `var` inside a function
  is now a semantic error that says so. Pass the value as a parameter instead.

### 6b. Float math built-ins fail on float literals
- `say floor(2.7)`, `ceil(2.1)`, `abs(-2.5)`, `sqrt(2.0)`, `sin(1.0)` produce Rust that does not compile
  (`ambiguous numeric type {float}`). Store the value in a variable first: `var f = 2.7` then `say floor(f)`.
  Integer literals work (`sqrt(16)`).

### 6c. Unannotated `list` parameters fail to build
- `fn f(xs: list) -> int` fails to build (`cannot find type QwValue`). Use `xs: list[int]` or `list[str]`.

### 6. Closures need explicit function types
- Closures need explicit function types. Declare them as `-> fn(T) -> R` (see `cheat.md`).
  Inferred closure types were not tested.

### 7. Nested string interpolation edge cases
- Quotes inside `{...}` are handled. A quote directly after `{` still closes the string, so
  write `"{" + x + "}"` for a literal brace. An unclosed `{` is kept as literal text.

## Modules

### 18. Dotted imports and module variables (fixed)
- `import lib.helpers` loads `lib/helpers.qw`; the namespace is the last segment (`helpers.greet(...)`).
- Top-level variables in an imported file can be read and assigned as `mod.var`.
- Covered by `test_multi_file_dotted_import_and_module_vars` in `tests/compiler_tests.rs`.

### 19. No export control (open)
- Every top-level function in an imported file is public. There is no `private` keyword or `_` convention yet.
- Imported functions are also callable without the module prefix (`double(4)` as well as `mathx.double(4)`).

### 20. No warnings for name clashes or import cycles (open)
- If an imported `greet` and a local `greet` share a name, the local one silently wins.
- Circular imports load each file once and produce no warning. They work, but are not reported.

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

### 12. Stale extension folders (fixed)
- Old `qw.qw-language-1.0.0` and `1.0.1` folders have been deleted. Only `1.1.0` remains.

### 13. Running `qw.exe` locks the file
- Replacing `%USERPROFILE%\.cargo\bin\qw.exe` can fail while a `qw` process (often the LSP
  started by VS Code) is still running. Stop it first (`taskkill /IM qw.exe /F`) or restart VS Code.

## Environment

### 14. Two different `qw` programs on this machine (fixed)
- The old QW 0.8.5 `qw.exe` and its PATH entries have been removed. Only
  `%USERPROFILE%\.cargo\bin\qw.exe` (QW 4.0.0) is on PATH.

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
