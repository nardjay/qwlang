# QW Language (Rust compiler)

Ahead-of-time compiler for the `.qw` language: `src/` is the compiler (lexer → parser →
semantic → codegen to Rust), `tests/compiler_tests.rs` holds integration tests.

## Build & test
- Toolchain: `apk add --no-cache rust cargo` (Rust 1.87 on Alpine).
- Build: `cargo build` — binary at `target/debug/qw`.
- Tests: `cargo test` (integration tests shell out to `rustc`, so a toolchain is required).
- Manual checks: `./target/debug/qw check <file.qw> --strict`, `run`, `emit`, `build`, `fmt`.
- Examples: `examples/full_v2_demo.qw` (stdlib/closure demo), `examples/v4_features.qw`
  (keyword-safe names, typed empty lists, ranges, const, closures).

## Architecture notes
- `ExprKind::Call` carries `callee_is_var`: true when the callee is a local closure/function
  variable, so codegen emits `qw_v_x(..)` instead of `qw_fn_x(..)`. Set in `semantic.rs`,
  honoured in `codegen.rs` and `modules.rs` (variable calls must not be namespaced).
- Generated Rust prefixes: structs `qw_s_`, fields `qw_f_`, enums `qw_e_`, variants `QwV_`,
  functions `qw_fn_`, variables `qw_v_`. Each enum gets a `Display` impl that strips `QwV_`.
- `expect_ident` in `parser.rs` accepts QW keywords as names (block terminators `end`,
  `else`, `case`, `catch` excluded), which lets `match`/`type`/`async` be field and variant names.
  The mapping lives in the free function `keyword_name(&TokenKind)` at the bottom of `parser.rs`.
- Function types are spelled `fn(T1, T2) -> R` and are parsed in `parse_type_name`. The `fn`
  keyword arrives as `TokenKind::Fn` (never as `Ident("fn")`), so the `TokenKind::Fn` arm of
  `parse_type_name` must consume the `fn` token itself and then expect `(` directly — advancing
  twice silently mis-parses `-> fn(int) -> int` return types.
- `parse_type_name` returns `Result<QwType, QwError>`; do not wrap its result in `Ok(...)` at the
  call site — `?` already yields the `QwType`.
- Strict mode allows `[]`/`{}` literals against a declared container type via
  `SemanticAnalyzer::literal_fits_annotation`.
- `fmt.rs` is line-based with a block stack: `enum` bodies push `BlockKind::Enum` so keyword-named
  variants (`match`, `if`, `case`) don't open blocks, and `end)` closes a closure argument.
