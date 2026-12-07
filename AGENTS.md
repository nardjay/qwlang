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

## `--os` freestanding mode (Stage 0 of the OS roadmap)
- `qw build --os` / `qw emit --os` emit a `no_std` kernel. `compile_to_rust_os(src, file, strict)`
  (in `src/lib.rs`) is the entry point; it passes `os=true` to `CodeGenerator`.
- `CodeGenerator` has an `os: bool` field. In OS mode it emits `#![no_std]`, `#![no_main]`, a
  `#[panic_handler]`, a `Uart` (COM1) driver, and `#[no_mangle] pub extern "C" fn _start() -> !`
  instead of `fn main()`. `say` routes to `qw_kernel_print` (plain) / `qw_kernel_fmt(format_args!(..))`
  (interpolated) instead of `println!`.
- `QW_KERNEL_HELPERS_RS` in `src/runtime.rs` is the no_std helper set. It deliberately avoids
  `alloc::format!` (which needs a global allocator) — formatting goes through `core::format_args!`
  into a stack buffer (`StackBuf`). Do NOT reintroduce `alloc` there without adding a
  `#[global_allocator]`.
- The generated kernel compiles with `rustc --crate-type staticlib -C panic=abort` (unwinding panics
  are unavailable without std). The kernel template crate lives in `templates/kernel/`
  (`Cargo.toml` with `panic = "abort"`, `linker.ld` at 1M, `limine.cfg`).
- Test: `test_os_freestanding_codegen` in `tests/compiler_tests.rs` asserts the markers and compiles
  the emitted code as a staticlib.
