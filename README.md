# QW Programming Language (v4.0.0)

**QW v4.0.0** compiles ahead-of-time to safe, native Rust (`-C opt-level=3`) with Python-like readability and static type inference.

## What's New in v4.0.0

- **Range Loops**: `for i in 0..10` and `for i in 0..=10` compile to zero-allocation native Rust range loops.
- **Constants (`const`)**: `const MAX_USERS = 100` emits immutable Rust `let` bindings.
- **Full Module Namespacing**: Imported `struct`, `enum`, top-level `var`, and `fn` declarations are isolated by module namespace.
- **Pure-Rust HTTP Client (`http_get`, `http_post`)**: Uses `std::net::TcpStream` for `http://` URLs with zero external dependencies (`curl` is only used as a fallback for `https://`).

## Documentation

- [`cheat.md`](cheat.md) — beginner guide: variables, input, `if`, loops, functions, and a calculator
- [`CHANGELOG.md`](CHANGELOG.md) — release notes
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — compiler pipeline, code generation, LSP, and editor layout
- [`KNOW_ISSUE.md`](KNOW_ISSUE.md) — open bugs and workarounds
- [`PROJECT_STATE.md`](PROJECT_STATE.md) — current status, verification results, and next steps
- [`OS_ROADMAP.md`](OS_ROADMAP.md) — plan for bare-metal / OS work
- [`AGENTS.md`](AGENTS.md) — notes for contributors and coding agents

## CLI Reference

- `qw` / `qw repl` — Interactive REPL
- `qw run <file.qw> [--strict]` — Compile and execute
- `qw build <file.qw> [--strict]` — Compile optimized (`-C opt-level=3`) native binary
- `qw check <file.qw> [--strict]` — Type-check and validate without compiling
- `qw emit <file.qw> [--strict]` — Print generated Rust source
- `qw fmt <file.qw>` — Format `.qw` source in place
- `qw new <name>` — Scaffold a project with `qw.toml` (Cargo bridge)
- `qw install <git_url>` — Clone a `.qw` module into `modules/`
- `qw lsp` — Start stdio Language Server Protocol (JSON-RPC): live diagnostics, hover, completion

## Editor Support

Everything VS Code needs ships in this repo — no marketplace required.

| Path | What it does |
| --- | --- |
| `editors/vscode/` | QW extension: grammar, language config, dependency-free LSP client |
| `editors/qw-language-1.1.0.vsix` | Same extension packaged; `code --install-extension editors/qw-language-1.1.0.vsix` |
| `editors/qw-fileicon-preview.png` | The violet `qw` icon look (`~\AppData\Local\QW\icons\qw.ico` is installed for Explorer) |
| `.vscode/tasks.json` | Run / Check / Emit Rust / Build binary / OS kernel / Format + a QW problem matcher |
| `run-qw.bat` | Drag a `.qw` file onto it, or use the Explorer "Run with QW" menu entry |
| `scripts/test-lsp-client.js` | Drives the real `qw lsp` binary through the extension client with a stubbed VS Code API |

With the extension installed and the window reloaded:

- **Diagnostics as you type**, with the same messages as `qw check` (`[Semantic Error]`, `[Unused Variable]`, …)
- **Hover** shows inferred variable types, function signatures, and struct/enum layouts
- **Completion** offers your own functions, struct fields after `.`, local variables, builtins, and keywords
- **Status bar** shows `QW: strict` / `QW: relaxed` (click to toggle) and `✓ QW clean` / `✗ N error(s)`
- **Commands** (`Ctrl+Shift+P`): Run, Run (relaxed), Check, Emit Rust, Build Binary, New Project, Show output, Restart language server

Settings: `qw.compilerPath`, `qw.strictByDefault`, `qw.hover`, `qw.completion`.
- `qw version` / `qw help`
