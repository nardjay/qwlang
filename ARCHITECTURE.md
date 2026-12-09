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
| `check_source(src, file, strict)` | `check`, LSP diagnostics |
| `check_with_symbols(...)` | LSP (diagnostics plus `SymbolTable` for hover/completion) |

Errors are `QwError` values (`error.rs`) with a category (Lex, Parser, Semantic, …), file, line,
and column. The CLI prints them as `QW Error [Category]`. The LSP maps them to diagnostics.

## Source layout

| File | Lines | Role |
| --- | --- | --- |
| `src/main.rs` | ~342 | CLI dispatch, `.qw_build/` output, rustc/cargo invocation |
| `src/lib.rs` | ~96 | Public compile/check entry points |
| `src/lexer.rs` | ~427 | Tokenizer. Strings keep `{…}` interpolation spans intact |
| `src/token.rs` | ~103 | `TokenKind`, `Span` |
| `src/parser.rs` | ~1216 | Recursive-descent parser. Also builds interpolated string parts (`try_parse_interp`) |
| `src/ast.rs` | ~282 | AST node types |
| `src/types.rs` | ~82 | `QwType` |
| `src/semantic.rs` | ~1422 | Type inference, strict mode, unused-variable checks, `SymbolTable` |
| `src/modules.rs` | ~450 | Module loading, namespacing, module variable rewrite (`mod.var` → `mod__var`) |
| `src/codegen.rs` | ~1198 | Rust emission |
| `src/runtime.rs` | ~915 | Rust helper code embedded in generated programs (`say` formatting, `input`, `http_get`, `http_post`, …). `QW_DYN_RUNTIME_RS` is the dynamic `QwValue` fallback used when a program is not fully static |
| `src/fmt.rs` | ~81 | Line-based formatter with a block stack (`qw fmt`) |
| `src/repl.rs` | ~89 | `qw repl` |
| `src/cargo_bridge.rs` | ~132 | `qw new` scaffolding and `qw.toml` → `Cargo.toml` |
| `src/lsp.rs` | ~699 | JSON-RPC language server over stdio |
| `tests/compiler_tests.rs` | — | 36 integration tests (compile, run, LSP, modules) |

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

Strict mode is the **default**; `--relaxed` (alias `--no-strict`) turns it off and `--strict` is
still accepted as a no-op. Strict rejects any dynamic fallback, so an expression that would force
a `QwValue` is an error. Reading a variable whose type is already `Dyn` is not itself a fallback:
the error is raised where the dynamic type is created.

Dictionaries are not a fallback. A dict is `HashMap<String, QwValue>` with type-tagged keys
(`qw_key_of`: `s:`, `i:`, `f:`, `b:`, `n:`, so `d[5]` and `d["5"]` are separate entries), and
iterating one yields dynamic keys by design, which stays allowed.

`SemanticAnalyzer::literal_fits_annotation` lets `[]` and `{}` literals match a declared container type.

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

- `cargo test --test compiler_tests`: 46 tests. Includes compile-and-run, strict-mode checks
  (types, containers, call arguments), modules and imports, formatting, and LSP messages
  (diagnostics, hover, signature help).
- `node scripts/test-lsp-client.js` with `QW_EXE` set: 9 end-to-end checks against the release binary.

Note: generated programs are compiled with `rustc`, so a working Rust toolchain is required.
On this machine it is `stable-x86_64-pc-windows-gnu`.
