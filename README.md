# QW Programming Language

QW is a small, Python-style language that compiles to Rust. You write `.qw` files; the compiler
type-checks them, generates Rust, and calls `rustc` to produce a native program.

> **Status: early, experimental (v4.0.0).** QW works for small programs and teaching, but it is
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

```
$ qw run hello.qw
Name? Ada
Hello, Ada!
5
```

## How it works

```
.qw source → lexer → parser → semantic analysis → Rust codegen → rustc → native binary
```

- The compiler is a single Rust crate with **no external crate dependencies**.
- `--strict` turns on a static-typing check that rejects any dynamic (`QwValue`) fallback.
- The language server (`qw lsp`) reuses the same front end, so editor errors match `qw check`.

Details: [`ARCHITECTURE.md`](ARCHITECTURE.md).

## Requirements

- Rust toolchain (`rustup`). On Windows this repo was built with `stable-x86_64-pc-windows-gnu`.
  The MSVC toolchain was not tested.
- `curl` on your PATH, only if your program uses `https://` URLs.
- For `qw build --os` only: the `x86_64-unknown-none` target (`rustup target add x86_64-unknown-none`).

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

## Language at a glance

| Feature | Example |
| --- | --- |
| Output | `say "x = {x}"` |
| Input | `var s = input("prompt ")` (returns text; use `num(s)` for numbers) |
| Variables / constants | `var n = 1`, `const MAX = 100` |
| Conditionals | `if … else if … else … end` (there is no `elsif`) |
| Loops | `while`, `for i in 0..10`, `for i in 0..=10`, `repeat` |
| Functions | `fn add(a: int, b: int) -> int … end` |
| Closures | give the function type: `var f: fn(int) -> int = fn(x: int) -> int … end` |
| Structs / enums / `match` | supported; see `examples/v4_features.qw` |
| Dictionaries | `var d = {"a": 1}`; `d["a"]`, `d.a`, `d["b"] = 2`, `len(d)` |
| Concurrency | `spawn` and `join_task` |
| HTTP | `http_get`, `http_post` (`http://` in pure Rust; `https://` via `curl`) |
| Modules | `qw install <git_url>` clones a module into `modules/` |

Integer division truncates: `7 / 2` is `3`. Use `7.0 / 2.0` for `3.5`.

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
| `qw emit --os` / `qw build --os` | Freestanding `no_std` output (experimental, see below) |

`--strict` rejects dynamic fallbacks. It currently rejects dictionaries with mixed value types
(see [`KNOW_ISSUE.md`](KNOW_ISSUE.md) #1).

## Editor support (VS Code)

The extension is in `editors/vscode/`. A packaged copy is `editors/qw-language-1.1.0.vsix`:

```sh
code --install-extension editors/qw-language-1.1.0.vsix
```

Then run **Developer: Reload Window**. You get:

- Syntax highlighting and a `.qw` file icon
- Live diagnostics (same messages as `qw check`)
- Hover for types, function signatures, and struct/enum layouts
- Completion for functions, struct fields after `.`, locals, builtins, and keywords
- Signature help for functions
- A status bar item showing strict/relaxed mode and the error count
- Commands: Run, Check, Emit Rust, Build Binary, Restart Language Server, Show Output

Settings: `qw.compilerPath`, `qw.strictByDefault`, `qw.hover`, `qw.completion`.

`.vscode/tasks.json` provides Run / Check / Build tasks, and `run-qw.bat` runs a file from
Explorer. The LSP has no go-to-definition, rename, or formatting yet.

## Known limitations

These are real and tracked in [`KNOW_ISSUE.md`](KNOW_ISSUE.md):

- **Dictionaries are partly working.** Mixed-value dicts fail `--strict`. `var d: dict[str, int] = …`
  does not parse. Only string keys are supported.
- **`elsif` gives a vague error.** Use `else if`.
- **`--os` is Stage 0 only.** It emits a `no_std` library with a COM1 serial driver. It does not
  yet produce a bootable image, and it has not been run in QEMU or on hardware.
- **Limited test coverage.** `cargo test --test compiler_tests` covers 18 cases. The LSP is tested
  with `node scripts/test-lsp-client.js`.
- **Generated code requires `rustc`.** Each `run`/`build` calls the Rust toolchain, so compile
  times are those of `rustc`.

## Project docs

- [`cheat.md`](cheat.md) — beginner guide
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — pipeline, code layout, LSP
- [`KNOW_ISSUE.md`](KNOW_ISSUE.md) — open bugs and workarounds
- [`PROJECT_STATE.md`](PROJECT_STATE.md) — current status and roadmap
- [`CHANGELOG.md`](CHANGELOG.md) — release notes
- [`OS_ROADMAP.md`](OS_ROADMAP.md) — plan for bare-metal work
- [`AGENTS.md`](AGENTS.md) — notes for contributors and coding agents

## Testing

```sh
cargo test --test compiler_tests          # 18 compiler tests
node scripts/test-lsp-client.js           # LSP tests (set QW_EXE to the qw binary)
```

## License

All rights reserved. See [`LICENSE`](LICENSE). You may not use, copy, modify, or redistribute this code without written permission from the author.
