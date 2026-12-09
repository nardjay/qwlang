# QW Architecture

QW is an ahead-of-time compiler. It translates `.qw` source into Rust, then calls `rustc` (or
`cargo` for projects) to produce a native binary. There is no separate backend.

## Pipeline

```
source.qw
  │
  ├─ lexer.rs      text → Token stream: keywords, literals, newlines
  ├─ parser.rs     tokens → AST (ast.rs)
  ├─ modules.rs    resolves `import` (dotted `lib.helpers` → `lib/helpers.qw`), prefixes imported names with <module>__
  ├─ semantic.rs   types, scopes, strict-mode checks, warnings, SymbolTable
  ├─ codegen.rs    AST → Rust source text (uses runtime.rs helpers)
  └─ main.rs       writes .qw_build/<name>.rs, runs rustc / cargo, runs the binary
```

Entry points in `src/lib.rs`:

| Function | Used by |
| --- | --- |
| `compile_to_rust(src, file, strict)` | `run`, `build`, `emit`, `repl` |
| `compile_to_rust_os(src, file, strict)` | `build --os`, `emit --os` |
| `check_source(src, file, strict)` | `check`, LSP diagnostics |
| `check_with_symbols(...)` | LSP (diagnostics plus `SymbolTable` for hover/completion) |

Errors are `QwError` values (`error.rs`) with a category (Lex, Parser, Semantic, …), file, line,
and column. The CLI prints them as `QW Error [Category]`. The LSP maps them to diagnostics.

## Source layout

| File | Lines | Role |
| --- | --- | --- |
| `src/main.rs` | ~316 | CLI dispatch, `.qw_build/` output, rustc/cargo invocation, `--os` build |
| `src/lib.rs` | ~96 | Public compile/check entry points |
| `src/lexer.rs` | ~427 | Tokenizer. Strings keep `{…}` interpolation spans intact |
| `src/token.rs` | ~103 | `TokenKind`, `Span` |
| `src/parser.rs` | ~1216 | Recursive-descent parser. Also builds interpolated string parts (`try_parse_interp`) |
| `src/ast.rs` | ~282 | AST node types |
| `src/types.rs` | ~82 | `QwType` |
| `src/semantic.rs` | ~1422 | Type inference, strict mode, unused-variable checks, `SymbolTable` |
| `src/modules.rs` | ~450 | Module loading, namespacing, module variable rewrite (`mod.var` → `mod__var`) |
| `src/codegen.rs` | ~1133 | Rust emission (hosted and `--os` modes) |
| `src/runtime.rs` | ~915 | Rust helper code embedded in generated programs (`say` formatting, `input`, `http_get`, `http_post`, …). `QW_KERNEL_HELPERS_RS` is the `no_std` set |
| `src/fmt.rs` | ~81 | Line-based formatter with a block stack (`qw fmt`) |
| `src/repl.rs` | ~89 | `qw repl` |
| `src/cargo_bridge.rs` | ~132 | `qw new` scaffolding and `qw.toml` → `Cargo.toml` |
| `src/lsp.rs` | ~699 | JSON-RPC language server over stdio |
| `tests/compiler_tests.rs` | — | 18 integration tests (compile, run, LSP, `--os` staticlib) |

## Code generation conventions

Generated Rust names are prefixed to avoid collisions with Rust keywords and runtime helpers:

| QW item | Rust name |
| --- | --- |
| function | `qw_fn_<name>` |
| variable | `qw_v_<name>` |
| struct | `qw_s_<name>` |
| struct field | `qw_f_<name>` |
| enum | `qw_e_<name>` (has a `Display` impl that strips `QwV_`) |
| enum variant | `QwV_<name>` |

Variable calls (closures held in a variable) set `ExprKind::Call { callee_is_var: true }` in
`semantic.rs`. Codegen then emits `qw_v_x(...)` and modules skip namespacing them.

Keywords can be used as field and variant names. `expect_ident` in `parser.rs` accepts them via
`keyword_name(&TokenKind)`. Block terminators (`end`, `else`, `case`, `catch`) are excluded.

Function types are written `fn(T1, T2) -> R`. The `fn` keyword arrives as `TokenKind::Fn`.

## Strict mode

`--strict` turns some relaxed checks into errors. Any dynamic fallback is rejected,
and so is any dict, because dict types trigger the dynamic fallback (see `KNOW_ISSUE.md`).
`SemanticAnalyzer::literal_fits_annotation` lets `[]` and `{}` literals match a declared container type.

## `--os` freestanding mode

`CodeGenerator` has an `os: bool` field. When it's set, the output:

- starts with `#![no_std]` and `#![no_main]`
- includes a `#[panic_handler]`
- includes a COM1 (`0x3F8`) `Uart` driver
- defines `#[no_mangle] pub extern "C" fn _start() -> !`
- routes `say` to `qw_kernel_print` / `qw_kernel_fmt(format_args!(…))`

The helpers avoid `alloc`. Formatting writes into a stack buffer (`StackBuf`). Don't add
`alloc::format!` without also adding a `#[global_allocator]`.

`build --os` compiles with `rustc --crate-type staticlib --target x86_64-unknown-none -C panic=abort`.
The kernel template and linker script are in `templates/kernel/`. Roadmap stages are in `OS_ROADMAP.md`.

## Language server (`qw lsp`)

`src/lsp.rs` is dependency-free. JSON is built from raw-string templates and escaped with
`escape_json_str`. Requests are read as `Content-Length` frames on stdio.

| Method | Behaviour |
| --- | --- |
| `initialize` | Advertises hover, completion (`.`, `(`), and signatureHelp (`(`, `,`). Full text sync |
| `textDocument/didOpen`, `didChange`, `didSave` | Re-run `check_with_symbols`, publish diagnostics |
| `textDocument/didClose` | Drops the document state |
| `textDocument/hover` | Variable types, function signatures, struct/enum layouts, builtin docs |
| `textDocument/completion` | User functions, builtins (`BUILTIN_TABLE`), variables, struct fields after `.`, enum variants, keywords. Filtered by the prefix left of the cursor |
| `textDocument/signatureHelp` | Active parameter from comma count. User functions from the symbol table, builtins from the catalogue |
| `shutdown` / `exit` | Standard lifecycle. Unknown methods get `MethodNotFound` |

If an edit doesn't parse, the server keeps the last good symbol table so completion still works.
`BUILTIN_TABLE` takes precedence over analyzer signatures for builtins.

## Editor integration

| Path | Role |
| --- | --- |
| `editors/vscode/client/extension.js` | Spawns `qw lsp`, registers providers, status bar, commands |
| `editors/vscode/syntaxes/qw.tmLanguage.json` | TextMate grammar |
| `editors/vscode/package.json` | Extension manifest (version 1.2.0) |
| `editors/qw-language-1.2.0.vsix` | Packaged extension |
| `scripts/test-lsp-client.js` | Runs the extension client against the real `qw lsp` with a stubbed VS Code API |
| `.vscode/tasks.json` | Workspace tasks and QW problem matcher |
| `run-qw.bat` | Drag-and-drop / Explorer "Run with QW" target |

## Tests

- `cargo test --test compiler_tests`: 18 tests. Includes compile-and-run, strict-mode checks,
  `--os` codegen (checked and compiled as a staticlib), and LSP messages (diagnostics, hover, signature help).
- `node scripts/test-lsp-client.js` with `QW_EXE` set: 9 end-to-end checks against the release binary.

Note: generated programs are compiled with `rustc`, so a working Rust toolchain is required.
On this machine it is `stable-x86_64-pc-windows-gnu`.
