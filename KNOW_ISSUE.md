# Known Issues

Status as of QW v4.0.0 (unreleased changes included). Each item lists the symptom, a workaround
where one exists, and where the fix would go.

## Bug severity index

Severity: **Critical** = data loss or security; **Major** = ordinary code fails to build or run, or a feature
is unusable; **Moderate** = wrong result or editor misbehaviour with a workaround; **Minor** = documented
limitation, cosmetic, or design choice.

Every fixed bug gets a regression test in `tests/compiler_tests.rs` before it is marked fixed.

| ID | Severity | Bug | Status |
|---|---|---|---|
| C1 | Critical | `qw new <name>` overwrites an existing `main.qw` / `qw.toml` without warning | Fixed |
| M1 | Major | Struct and enum types from an imported module cannot be used by the importer (`Undefined struct`) | Fixed |
| M2 | Major | Float-literal math builtins (`floor(2.7)`) fail to build | Fixed |
| M3 | Major | Unannotated `list` parameter fails to build | Fixed |
| M4 | Major | HTTP server handler receives only method and path, not the request body | Open (needs design sign-off) |
| D1 | Moderate | Signature help counts commas inside nested calls | Fixed |
| D2 | Moderate | URI decoding handles only `%20` | Fixed |
| D3 | Moderate | LSP columns count characters, not UTF-16 code units | Fixed |
| D4 | Moderate | LSP keeps stale symbols after a document becomes valid and empty | Open |
| D5 | Moderate | `qw new` accepts paths outside the current folder and names that break the generated TOML | Open |
| D6 | Moderate | Dict type annotation (`dict[str, int]`) parses but values are not checked (item 2) | Open |
| D7 | Moderate | JSON-RPC fields are read by substring search; string ids containing commas break | Fixed |
| N1 | Minor | `"{"q"}"`: a quote right after `{` ends the string (item 7) | Documented |
| N2 | Minor | Closures need explicit `-> fn(T) -> R` types (item 6) | Documented |
| N3 | Minor | No export control; module functions are public (item 19) | Partly fixed: `private fn` added; bare calls to public functions still work |
| N4 | Minor | HTTPS needs `curl` on PATH (item 16) | Documented |
| N5 | Minor | LSP lacks go-to-definition, rename, and references (item 11) | Open |
| N6 | Minor | Empty `list` in strict mode needs a type annotation | Documented |

## Dictionaries

### 1. Strict mode with mixed-type dicts
- `var d = {"a": 1, "b": "x", "c": true}` now passes `qw check --strict`. Reads, writes, `d.key`, and
  `len(d)` work in strict mode. Values are stored as `QwValue`, so you must handle a value's type yourself.

### 2. Dict type annotation parses but is not enforced
- `var d: dict[str, int] = {"a": "x"}` parses and passes `--strict`, but `"x"` is not rejected.
  Only the syntax is accepted.

### 3. Integer dict keys
- `d[5] = "five"` and `d[5]` work. Int keys are stored as decimal text, so `d[5]` and `d["5"]` are the same entry.

### 4. Dict behaviour
- Verified: string and int keys (literal and variable), `d.score` dot access, `d["x"] = v`, `d.newkey = v`,
  `d.score += 5`, `len(d)`, and `"{d["a"]}"` interpolation.

## Syntax

### 5. `elsif`
- `elsif` is an alias for `else if`. The lexer rewrites it (`src/lexer.rs`), so `if / elsif / else / end` works.

### 6a. Functions cannot read top-level variables
- Functions only see their own parameters and locals. Reading a top-level `var` inside a function
  is now a semantic error that says so. Pass the value as a parameter instead.

### 6. Closures need explicit function types
- Closures need explicit function types. Declare them as `-> fn(T) -> R` (see `cheat.md`).
  Inferred closure types were not tested.

### 7. Nested string interpolation edge cases
- Quotes inside `{...}` are handled. A quote directly after `{` still closes the string, so
  write `"{" + x + "}"` for a literal brace. An unclosed `{` is kept as literal text.

## Modules

### 18. Dotted imports and module variables
- `import lib.helpers` loads `lib/helpers.qw`; the namespace is the last segment (`helpers.greet(...)`).
- Top-level variables in an imported file can be read and assigned as `mod.var`.
- Covered by `test_multi_file_dotted_import_and_module_vars` in `tests/compiler_tests.rs`.

### 19. Export control (partly fixed)
- **Fixed**: `private fn helper()` in a module hides it from importers. `util.helper()` is an error and a bare `helper()` does not resolve. The module's own code can still call it.
- **Open**: every other top-level function in an imported file is public, and imported functions are also callable without the module prefix (`double(4)` as well as `mathx.double(4)`). Removing the bare form would break existing code, so it needs a decision.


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
- Old `qw.qw-language-1.0.0` and `1.0.1` folders have been deleted. Only `1.1.0` remains.

### 13. Running `qw.exe` locks the file
- Replacing `%USERPROFILE%\.cargo\bin\qw.exe` can fail while a `qw` process (often the LSP
  started by VS Code) is still running. Stop it first (`taskkill /IM qw.exe /F`) or restart VS Code.

## Environment

### 14. Two different `qw` programs on this machine
- The old QW 0.8.5 `qw.exe` and its PATH entries have been removed. Only
  `%USERPROFILE%\.cargo\bin\qw.exe` (QW 4.0.0) is on PATH.

### 15. Toolchain is GNU, not MSVC
- The Rust toolchain is `stable-x86_64-pc-windows-gnu`. MSVC is not installed because the VS
  Build Tools C++ workload was unavailable. The GNU toolchain ships its own linker, so builds
  work, but this must be kept in mind when copying build instructions from other projects.

### 16. HTTPS needs `curl`
- `http_get` and `http_post` use pure-Rust TCP for `http://`. `https://` shells out to `curl`,
  which must be on PATH.
