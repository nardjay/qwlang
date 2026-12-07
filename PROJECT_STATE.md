# Project State

Snapshot of where QW stands. Update it when a milestone changes.

## Version

- Compiler: **4.0.0** (`Cargo.toml`)
- VS Code extension: **1.1.0** (`editors/vscode/`, packaged as `editors/qw-language-1.1.0.vsix`)
- Unreleased changes are listed in `CHANGELOG.md` under `## Unreleased`.

## Health

| Check | Result |
| --- | --- |
| `cargo test --test compiler_tests` | 18 passed, 0 failed |
| `node scripts/test-lsp-client.js` (with `QW_EXE`) | 9 of 9 pass |
| `qw check examples/calculator.qw --strict` | passes |
| `qw emit --os examples/kernel.qw` | emits `no_std` code |

Last test run: this session, against the current `src/`.

## What works

- **Core language**: variables, functions, closures (explicit `-> fn(T) -> R` types), structs,
  enums, `match`, loops (`while`, `for`, ranges, `repeat`), `spawn`/`join_task`, string
  interpolation (nested quotes inside `{…}` are supported), `input`, `num`, `len`, `split`, `trim`.
- **Commands**: `run`, `build`, `check` (with `--strict`), `emit`, `fmt`, `repl`, `new`, `lsp`,
  and `build --os` / `emit --os`.
- **Language server**: diagnostics, hover, completion, and signature help. Uses the semantic
  `SymbolTable` and keeps the last good symbols while the file has errors.
- **Editor**: VS Code extension with syntax highlighting, the LSP client, a QW file icon, and
  tasks (`.vscode/tasks.json`). Explorer has a `.qw` association and a "Run with QW" menu entry
  (`run-qw.bat`).
- **Examples**: `quickstart.qw`, `dict_demo.qw`, `calculator.qw`, `kernel.qw`, and others in `examples/`.
- **Docs**: `README.md`, `cheat.md` (beginner guide), `CHANGELOG.md`, `ARCHITECTURE.md`,
  `KNOW_ISSUE.md`, `OS_ROADMAP.md`, `AGENTS.md`.

## What is partial or broken

- **Dictionaries**: work for basic dot access and literal keys in relaxed mode. Broken: type
  annotations, variable keys, strict mode. See `KNOW_ISSUE.md` #1-#4.
- **`--os` mode**: Stage 0 only. A `no_std` staticlib with a serial driver is produced, but
  `qw build --os` does not yet make a bootable image. Stages 1-3 are not started.
- **`elsif`**: rejected with an unhelpful message. Use `else if`.
- **Integer division**: `7 / 2` is `3`. Use `7.0 / 2.0` for `3.5`.

## Roadmap

1. **Dict fixes**: type annotations, variable keys, strict-mode support.
2. **OS Stage 0 finish**: wire `build --os` through `templates/kernel/` (linker script, target
   `x86_64-unknown-none`) to produce a bootable image.
3. **OS Stage 1**: raw pointers, volatile I/O, and other low-level primitives. Details in `OS_ROADMAP.md`.
4. **Editor**: go-to-definition and formatting in the LSP.

## Environment notes (this machine)

- Rust toolchain: `stable-x86_64-pc-windows-gnu`. Also has `x86_64-unknown-none`.
- Binary: `%USERPROFILE%\.cargo\bin\qw.exe` (4.0.0). An older, unrelated `qw` 0.8.5 is still on disk.
- Pagefile: `C:\pagefile.sys` 4096 / 12288 MB. Needed for VS Code on 7 GB RAM.
- JAY language removed. Its uninstall steps were followed.
