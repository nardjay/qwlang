# QW Programming Language

QW is a small, Python-style language that compiles to Rust. You write `.qw` files; the compiler
type-checks them, generates Rust, and calls `rustc` to produce a native program.

> **Status: early, experimental (v4.5.0).** QW works for small programs and teaching, but it is
> not production-ready. The known gaps are listed honestly below and in
> [`KNOW_ISSUE.md`](KNOW_ISSUE.md).

```qw
var name = input("Name? ")
say "Hello, {name}!"

fn add(a: int, b: int) -> int
    return a + b
end

say add(2, 3)
```

```text
$ qw run hello.qw
Name? Ada
Hello, Ada!
5
```

## Why QW exists

The short version: **Python you can trust, and native code you can read.** Three ideas drive the
design, and you can see each one in the code rather than only in this file.

- **Approachable beats clever.** Blocks end with `end`, `say` prints, and there is a real language
  server with hover types, completion and diagnostics — because "the error came from `rustc`, in
  Rust, after a full rebuild" is the wall that stops beginners. [`cheat.md`](cheat.md) is written
  for someone who has not written a program before.
- **Static typing is the lesson, and it is optional.** The same source is either dynamic (a
  `QwValue` fallback) or fully static, and `--strict` tells you which and refuses the fallback. That
  contrast is something Python cannot demonstrate and Rust makes mandatory, so you can feel what
  types buy you instead of being told.
- **Rust is the target, not a hidden VM.** `qw emit` prints the generated Rust, and
  `.qw_build/<name>.rs` is kept on disk, so the translation of your loop or your struct is readable.
  It also keeps the compiler small enough for one person to hold in their head: one crate, no
  external dependencies, about 9,000 lines across 16 files for the whole pipeline.

The scope is deliberately narrow: **a small program that does a real thing** — a calculator, a
counter window, a to-do app, an echo server. That is what the builtins are for (GUI, HTTP, threads,
files, `std.*`). It is not aiming at systems programming, package ecosystems, or production
services, and the experimental bare-metal kernel mode was removed in 4.5.0 for exactly that reason.

QW is a personal language project published under a restrictive licence (see
[`LICENSE`](LICENSE)): the goal is the language and the toolchain, not adoption. If you want to use
it in a course or copy from it, ask — and the honest status of the whole thing is in
[`PROJECT_STATE.md`](PROJECT_STATE.md).

## How it works

```text
.qw source → lexer → parser → semantic analysis → Rust codegen → rustc → native binary
```

- The compiler is a single Rust crate with **no external crate dependencies**.
- `--strict` turns on a static-typing check that rejects any dynamic (`QwValue`) fallback.
- The language server (`qw lsp`) reuses the same front end. The VS Code extension enables strict
  mode by default; set `qw.strictByDefault` to `false` if you want it to match plain `qw check`.

Details: [`ARCHITECTURE.md`](ARCHITECTURE.md).

## Requirements

- Rust toolchain (`rustup`). On Windows this repo was built with `stable-x86_64-pc-windows-gnu`.
  The MSVC toolchain was not tested.
- `curl` on your PATH, only if your program uses `https://` URLs.

## Install

**Windows** (from the repo root):

```bat
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

**Any OS** (Rust required):

```sh
cargo install --path .
```

Both put `qw` in `~/.cargo/bin`, which rustup already adds to PATH. Check it works with `qw version`.

### Update

```sh
qw update
```

This runs `git pull --ff-only` in the source repo and rebuilds `qw`. It works only for a source install, and it needs the repo folder to still exist where it was built.

### Uninstall

```bat
powershell -ExecutionPolicy Bypass -File scripts\uninstall.ps1
```

This removes `qw.exe` and the VS Code extension. Add `-KeepExtension` to keep the extension. It does not touch your `.qw` files or the source repo.

## Quick start

```sh
qw run examples/quickstart.qw       # compile and run
qw check examples/calculator.qw     # type-check only
qw check --strict examples/simple.qw
qw build examples/simple.qw         # produces an executable
qw emit examples/simple.qw          # print the generated Rust
```

For a beginner tutorial, read [`cheat.md`](cheat.md).

### First native GUI

The starter UI is built in QW with `std.ui` and renders in a native window using Macroquad.
From the repository checkout, run `cargo run -- run examples\gui_counter\main.qw --strict`.
The native API currently provides a draw callback, text/headings, and clickable buttons with
explicit pixel coordinates. The calculator example is intentionally built from those basic
widgets. The example's `qw.toml` declares the Rust rendering dependency; Cargo downloads and
compiles it on the first run. **Compiled dependencies are cached machine-wide** in the
shared target directory (`%LOCALAPPDATA%\qw\cargo-target` on Windows, `~/.cache/qw/cargo-target`
elsewhere), so the first GUI project pays for Macroquad once and every later GUI project starts
in seconds instead of minutes. Successful `.qw` builds are cached in `.qw_build`
(content-hashed: an unchanged file does not re-run the compiler at all), and Cargo skips registry
access unless `qw.toml` changes. Set `QW_CARGO_TARGET_DIR` to relocate the shared cache, or
`QW_CARGO_TARGET_DIR=local` to go back to a per-project `.qw_build/cargo_app/target`. Development builds omit Rust debug symbols to reduce build time and size.

## Language at a glance

| Feature | Example |
| --- | --- |
| Output | `say "x = {x}"` |
| Input | `var s = input("prompt ")` (returns text; use `num(s)` for numbers) |
| Variables / constants | `var n = 1`, `const MAX = 100`, `const MAX: int = 100` |
| Conditionals | `if … else if … else … end` (`elsif` also works) |
| Loops | `while`, `for i in 0..10`, `for i in 0..=10`, `repeat` |
| Functions | `fn add(a: int, b: int) -> int … end` |
| Closures | give the function type: `var f: fn(int) -> int = fn(x: int) -> int … end` |
| Structs / enums / `match` | supported; see `examples/v4_features.qw` |
| Dictionaries | `var d = {"a": 1, 5: "x"}`; `d["a"]`, `d.a`, `d[5]`, `d["b"] = 2`, `len(d)` |
| Concurrency | `spawn` and `join_task` |
| GUI | `import std.ui`, `ui.window`, `ui.heading`, `ui.text`, and `ui.button` |
| Modules | `qw install <git_url>` clones a module into `modules/` |

Division: `/` always gives a decimal (`7 / 2` is `3.5`). `//` is floor division (`7 // 2` is `3`,
`-7 // 2` is `-4`).

## CLI

| Command | What it does |
| --- | --- |
| `qw` / `qw repl` | Interactive REPL |
| `qw run <file.qw> [--strict]` | Compile and execute |
| `qw build <file.qw> [--strict]` | Build an optimized native executable |
| `qw check <file.qw> [--strict]` | Type-check without building |
| `qw emit <file.qw> [--strict]` | Print the generated Rust |
| `qw fmt <file.qw>` | Format a file in place |
| `qw new <name>` | Scaffold a project with `qw.toml` |
| `qw install <git_url>` | Install a module repository |
| `qw update` | Pull the source repo and reinstall `qw` |
| `qw lsp` | Start the language server (stdio) |

`--strict` rejects dynamic fallbacks. Dictionaries with mixed value types are accepted.

## Editor support (VS Code)

The extension is in `editors/vscode/`. A packaged copy is `editors/qw-language-1.2.0.vsix`:

```sh
code --install-extension editors/qw-language-1.2.0.vsix
```

Then run **Developer: Reload Window**. You get:

- Syntax highlighting and a `.qw` file icon
- Live diagnostics from the same checker as `qw check` (strictness follows `qw.strictByDefault`)
- Hover for types, function signatures, and struct/enum layouts
- Completion for functions, struct fields after `.`, locals, builtins, and keywords
- Signature help for functions
- A status bar item showing whether the language server is running
- Commands: Run, Check, Emit Rust, Build Binary, Restart Language Server, Show Output

Settings: `qw.compilerPath`, `qw.strictByDefault`, `qw.hover`, `qw.completion`.

`.vscode/tasks.json` provides Run / Check / Build tasks, and `run-qw.bat` runs a file from
Explorer. The LSP has no go-to-definition, rename, or formatting yet.

## Project docs

- [`cheat.md`](cheat.md) — beginner guide
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — pipeline, code layout, LSP
- [`KNOW_ISSUE.md`](KNOW_ISSUE.md) — open bugs and workarounds
- [`BUGS_AND_IMPROVEMENTS.md`](BUGS_AND_IMPROVEMENTS.md) — full findings log with a status table
- [`PROJECT_STATE.md`](PROJECT_STATE.md) — current status and roadmap
- [`CHANGELOG.md`](CHANGELOG.md) — release notes
- [`AGENTS.md`](AGENTS.md) — notes for contributors and coding agents

## Testing

```sh
cargo test --test compiler_tests
cargo test --lib lsp::tests
node scripts/test-lsp-client.js           # LSP tests (set QW_EXE to the qw binary)
```

## License

All rights reserved. See [`LICENSE`](LICENSE). You may not use, copy, modify, or redistribute this code without written permission from the author.
