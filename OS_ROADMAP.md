# QW → OS Roadmap (handoff for the next coding agent)

This document is the single source of truth for the ongoing effort to let the **QW language**
build an OS (and systems software). It was written mid-work, so it records exactly where things
stand and what the next agent should do next.

---

## Goal

Make QW capable of producing freestanding (bare-metal) kernels and systems software. QW already
compiles to Rust and invokes `rustc`, so the strategy is a **`no_std` freestanding codegen mode**
plus low-level primitives — not a new backend.

## The approved plan (stages)

- **Stage 0 — Freestanding codegen (`qw --os`)** → *mostly done, see below.*
- **Stage 1 — Low-level primitives**: raw pointers (`*const T`/`*mut T`), volatile I/O
  (`volatile_read`/`volatile_write`), integer↔pointer casts, `extern`/`asm!` escape hatch.
- **Stage 2 — Minimal kernel stdlib**: VGA text driver, serial (COM1) driver, a bump/linked-list
  allocator, interrupt/exception stubs, `print`/`println` routing to serial/VGA.
- **Stage 3 — Systems-language features**: generics/traits, a `Result`-style error construct,
  concurrency primitives (atomics, `Task`), FFI to C.

---

## Current state (what is DONE)

### Stage 0 — implemented and verified

- **`--os` flag** added to the CLI: `qw build --os <file.qw>`, `qw emit --os <file.qw>`,
  `qw build --os --strict`. Help text documents it.
- **`compile_to_rust_os(src, file, strict)`** in `src/lib.rs` is the OS-mode entry point. It runs
  the same pipeline (lexer → parser → semantic) and passes `os=true` to `CodeGenerator`.
- **`CodeGenerator`** (in `src/codegen.rs`) gained an `os: bool` field. In OS mode it emits:
  - `#![no_std]` and `#![no_main]`
  - a `#[panic_handler]` (loops after writing a panic message to serial)
  - a `Uart` (COM1, `0x3F8`) driver
  - `#[no_mangle] pub extern "C" fn _start() -> !` instead of `fn main()`
  - `say` routed to `qw_kernel_print("...")` (plain) / `qw_kernel_fmt(format_args!(...))`
    (interpolated) instead of `println!`
- **`QW_KERNEL_HELPERS_RS`** in `src/runtime.rs`: the `no_std` helper set.
- **Kernel template crate** in `templates/kernel/`: `Cargo.toml` (`panic = "abort"`),
  `linker.ld` (loads at 1M), `limine.cfg` (bootloader config), `src/main.rs` (a minimal working
  kernel), `README.md` (build instructions).
- **Test**: `test_os_freestanding_codegen` in `tests/compiler_tests.rs` asserts the markers and
  compiles the emitted code with `rustc --crate-type staticlib -C panic=abort`.

### Verified green (as of handoff)

- `cargo build` — clean (one harmless incremental-gc warning).
- `cargo test` — **16 passed, 0 failed** (includes the new OS test).
- `./target/debug/qw emit --os examples/kernel.qw --strict` → compiles as a `no_std` staticlib.
- `examples/kernel.qw` is a working demo kernel (prints to serial, loops).

---

## What the next agent should do

### Immediate: finish Stage 0 (small remaining gaps)

1. **`qw build --os` should produce a bootable image**, not just a binary. Right now
   `build_artifacts` compiles the emitted Rust with `rustc` directly. To make a real bootable
   image, wire `--os` through the `templates/kernel/` crate: copy/emit the generated source into
   the template, then build with `cargo build --release --target x86_64-unknown-none` and link
   with `linker.ld` (or invoke `rustc` with `--target x86_64-unknown-none -C link-arg=-T...`).
   Note the bare-metal target must be installed (`rustup target add x86_64-unknown-none`).
2. Consider adding `qw build --os` → `iso`/`img` packaging (grub-mkrescue or Limine) in the
   template README.

### Then: Stage 1 (low-level primitives)

- Add raw pointer types to `src/types.rs`/`src/ast.rs` (`*const T`, `*mut T`), parser support in
  `src/parser.rs`, and codegen in `src/codegen.rs`.
- Add builtins `volatile_read(addr)`, `volatile_write(addr, val)`, integer↔pointer casts, and an
  `extern`/`asm!` escape hatch.
- Verify with unit + integration tests, and a tiny VGA-buffer driver example that writes to
  `0xB8000` and compiles under `--os`.

### Then: Stage 2 (kernel stdlib) and Stage 3 (systems features)

See the plan above. Stage 3 is a larger, longer effort.

---

## Key technical gotchas (learned the hard way)

- **No `alloc::format!` in the kernel helpers.** It requires a `#[global_allocator]`, which a
  kernel doesn't have yet. Formatting uses `core::format_args!` written into a stack buffer
  (`StackBuf` in `QW_KERNEL_HELPERS_RS`). If you add `alloc`, you MUST also add a global allocator.
- **Panics must be `abort`, not `unwind`.** Compile with `-C panic=abort` (or set
  `panic = "abort"` in the crate profile). Otherwise rustc errors "unwinding panics are not
  supported without std".
- **`fn` is a `TokenKind::Fn`, not an ident** (see AGENTS.md). Function-type parsing must consume
  the `fn` token exactly once.
- **The `_start` entry must be `#[no_mangle] pub extern "C"`** and diverge (`-> !`), ending in a
  `loop { core::hint::spin_loop(); }`.

---

## How to run / verify

```sh
cargo build                                   # compiler binary at target/debug/qw
cargo test                                    # 16 tests, all green
./target/debug/qw emit --os examples/kernel.qw --strict > /tmp/kernel.rs
rustc --crate-type staticlib --edition 2021 -C panic=abort /tmp/kernel.rs -o /tmp/libkernel.a
./target/debug/qw check examples/kernel.qw --strict
```

---

## Files touched by Stage 0

- `src/lib.rs` — added `compile_to_rust_os`.
- `src/main.rs` — `--os` flag; `cmd_emit`/`build_artifacts`/`cmd_build` take `os`.
- `src/codegen.rs` — `os` field; `_start` entry; OS-mode `say`; `emit_say_os`/`emit_say_std`.
- `src/runtime.rs` — added `QW_KERNEL_HELPERS_RS`.
- `tests/compiler_tests.rs` — `test_os_freestanding_codegen`.
- `examples/kernel.qw` — demo kernel.
- `templates/kernel/**` — kernel template crate (Cargo.toml, linker.ld, limine.cfg, main.rs, README).
- `AGENTS.md` — added the `--os` section.
