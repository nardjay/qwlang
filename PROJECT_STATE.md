# Project State

Snapshot of where QW stands. Update it when a milestone changes.

## Version

- Compiler: **4.4.0** (`Cargo.toml`; `qw version`, the generated-code header and the REPL banner all read `CARGO_PKG_VERSION`, so this cannot drift)
- VS Code extension: **1.2.0** (`editors/vscode/`, packaged as `editors/qw-language-1.2.0.vsix`)
- No unreleased changes: the working tree matches `## v4.4.0` in `CHANGELOG.md`.

## Health

| Check | Result |
| --- | --- |
| `cargo test --test compiler_tests` | 38 passed, 0 failed |
| `cargo test --lib` (LSP unit tests) | 5 passed, 0 failed |
| `node scripts/test-lsp-client.js` (with `QW_EXE`) | 9 of 9 pass |
| `qw check examples/*.qw --strict` | all 16 pass, plus `examples/gui_counter/main.qw` |
| `qw build examples/kernel.qw --os --strict` | links `.qw_build/kernel.elf`; `.limine_requests` present at 1 MiB |

Last test run: this session, against the current `src/`. The kernel ELF has not been
booted, so Limine acceptance is still unproven.

## What works

- **Core language**: variables, typed and untyped constants (`const MAX: int = 100`), closures (explicit `-> fn(T) -> R` types), structs,
  enums, `match`, loops (`while`, `for`, ranges, `repeat`), `spawn`/`join_task`, string
  interpolation (nested quotes inside `{…}` are supported), `input`, `num`, `len`, `split`, `trim`.
- **Commands**: `run`, `build`, `check` (with `--strict`), `emit`, `fmt`, `repl`, `new`, `lsp`,
  and `build --os` / `emit --os`.
- **Language server**: diagnostics, hover, completion, and signature help. Uses the semantic
  `SymbolTable` and keeps the last good symbols while the file has errors.
- **Editor**: VS Code extension with syntax highlighting, the LSP client, a QW file icon, and
  tasks (`.vscode/tasks.json`). Explorer has a `.qw` association and a "Run with QW" menu entry
  (`run-qw.bat`).
- **Modules**: `import name` and dotted `import lib.helpers` load user files; `mod.var` and `mod.const` read and write works, including a module binding that
  initializes from another module binding. Functions can be called with or without the module prefix.
- **Examples**: `quickstart.qw`, `dict_demo.qw`, `calculator.qw`, `kernel.qw`, and others in `examples/`.
- **Docs**: `README.md`, `cheat.md` (beginner guide), `CHANGELOG.md`, `ARCHITECTURE.md`,
  `KNOW_ISSUE.md`, `OS_ROADMAP.md`, `AGENTS.md`.

## What is partial or broken

- **Dictionaries**: string and int keys, dot access, mixed value types, strict mode, and
  `dict[str, V]` value enforcement all work. See `KNOW_ISSUE.md` for what is left.
- **`--os` mode**: Stage 0 only. A `no_std` staticlib with a serial driver is produced, but
  `qw build --os` does not yet make a bootable image. Stages 1-3 are not started.
- **Modules**: `private fn` hides a function from importers, and name clashes and import cycles
  warn. Public functions are still callable without the module prefix (N3). A function cannot read
  a module global; pass it as a parameter.
- **Division**: `/` gives a decimal (`7 / 2` is `3.5`); `//` floors (`-7 // 2` is `-4`).

## Roadmap

1. **OS Stage 0 finish**: wire `build --os` through `templates/kernel/` (linker script, target
   `x86_64-unknown-none`) to produce a bootable image.
2. **OS Stage 1**: raw pointers, volatile I/O, and other low-level primitives. Details in `OS_ROADMAP.md`.
3. **Editor**: go-to-definition and formatting in the LSP.

## Environment notes (this machine)

- Rust toolchain: `stable-x86_64-pc-windows-gnu`. Also has `x86_64-unknown-none`.
- Binary: `%USERPROFILE%\.cargo\bin\qw.exe` (4.3.0). An older, unrelated `qw` 0.8.5 is still on disk.
- Pagefile: `C:\pagefile.sys` 4096 / 12288 MB. Needed for VS Code on 7 GB RAM.
- JAY language removed. Its uninstall steps were followed.
