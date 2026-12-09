# QW → OS Roadmap

This document is the single source of truth for the ongoing effort to let the **QW language**
build an OS (and systems software). Implementation status distinguishes source changes from
features that have actually been built and boot-tested.

---

## Goal

Make QW capable of producing freestanding (bare-metal) kernels and systems software. QW already
compiles to Rust and invokes `rustc`, so the strategy is a **`no_std` freestanding codegen mode**
plus low-level primitives — not a new backend.

## The approved plan (stages)

- **Stage 0 — Freestanding codegen and Limine-loadable ELF (`qw --os`)** → codegen and ELF link verified to carry the Limine requests; booting still unverified.
- **Stage 1 — Low-level primitives**: raw pointers (`*const T`/`*mut T`), volatile I/O
  (`volatile_read`/`volatile_write`), integer↔pointer casts, `extern`/`asm!` escape hatch.
- **Stage 2 — Minimal kernel stdlib**: VGA text driver, serial (COM1) driver, a bump/linked-list
  allocator, interrupt/exception stubs, `print`/`println` routing to serial/VGA.
- **Stage 3 — Systems-language features**: generics/traits, a `Result`-style error construct,
  concurrency primitives (atomics, `Task`), FFI to C.

---

## Current state

### Stage 0 — ELF links with Limine requests; boot not yet verified

- **`--os` flag** added to the CLI: `qw build --os <file.qw>`, `qw emit --os <file.qw>`,
  `qw build --os --strict`. Help text documents it.
- **`compile_to_rust_os(src, file, strict)`** in `src/lib.rs` is the OS-mode entry point. It runs
  the same pipeline (lexer → parser → semantic) and passes `os=true` to `CodeGenerator`.
- **`CodeGenerator`** (in `src/codegen.rs`) gained an `os: bool` field. In OS mode it emits:
  - `#![no_std]` and `#![no_main]`
  - a `#[panic_handler]` (loops after writing a panic message to serial)
  - a `Uart` (COM1, `0x3F8`) driver using x86 port I/O instructions
  - Limine request markers and a base-revision request
  - `#[no_mangle] pub extern "C" fn _start() -> !` instead of `fn main()`
  - `say` routed to `qw_kernel_print("...")` (plain) / `qw_kernel_fmt(format_args!(...))`
    (interpolated) instead of `println!`
- **`QW_KERNEL_HELPERS_RS`** in `src/runtime.rs`: the `no_std` helper set.
- **Kernel template crate** in `templates/kernel/`: `Cargo.toml` (`panic = "abort"`),
  `.cargo/config.toml` (bare-metal target and linker flags), `linker.ld` (loads at 1 MiB and
  retains Limine sections), `limine.cfg`, and a minimal UART kernel.
- **`qw build --os <file.qw>`** is intended to link a Limine-loadable ELF kernel at
  `.qw_build/<file>.elf`, not a static library. The compiler does not yet package an ISO/disk
  image.
- **Supported QW subset:** integer/float/boolean operations, user functions, control flow,
  enums/structs using supported field types, integer `for` ranges, and direct `say` string literals
  or supported interpolation. Types or features needing `std`/`alloc` (strings as values,
  collections, closures, threads, exception handling, and OS/file/network builtins) are rejected
  with a QW diagnostic instead of failing later in generated Rust.
- **Verification:** the OS integration test compiles emitted code as a static library, and
  `test_os_freestanding_codegen` asserts the Limine request markers appear in the emitted source.
  `qw build examples/kernel.qw --os --strict` was run and the linked ELF (parsed from its section
  and program headers) puts a 72-byte `.limine_requests` at `0x100000` with the base-revision tag
  `0xf9562b2d5c95a6c8`, so the image is now describable to a bootloader. Actual Limine boot and QEMU
  serial output have **not been tested**.

---

## What the next agent should do

### Immediate: verify and finish Stage 0

1. ~~Install the target with `rustup target add x86_64-unknown-none`.~~ done on this machine.
2. ~~Run `qw build examples/kernel.qw --os --strict` and confirm the output is a valid x86_64
   ELF.~~ done: `examples/.qw_build/kernel.elf`, type EXEC, entry in `.text`, five `PT_LOAD`
   segments (requests read-only at `0x100000`, text read+exec at `0x101000`).
3. Package the ELF with Limine and boot it in QEMU with a serial console. **This is the next
   unverified step** — nothing has proven that Limine accepts this image yet.
4. Add build/boot checks to CI where the required target and tools are available.
5. Consider adding ISO/disk-image packaging after the ELF path is verified.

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
- **The `_start` entry must be `#[no_mangle] pub extern "C"`** and diverge (`-> !`). After QW's
  top-level statements finish, it disables interrupts and halts with `cli; hlt` rather than
  busy-spinning.

---

## How to run / verify

```sh
cargo build                                   # compiler binary at target/debug/qw
rustup target add x86_64-unknown-none
qw build examples/kernel.qw --os --strict  # outputs .qw_build/kernel.elf
```

The commands above are instructions, not a verification record. Build and boot testing for the
ELF change is pending. The old static-library codegen test does not prove that the linked ELF
boots.

```sh
cargo test --test compiler_tests test_os_freestanding_codegen
```

---

## Files touched by Stage 0

- `src/lib.rs` — added `compile_to_rust_os`.
- `src/main.rs` — `--os` flag; `cmd_emit`/`build_artifacts`/`cmd_build` take `os`; links an ELF.
- `src/codegen.rs` — `os` field; `_start` entry; OS-mode `say`; `emit_say_os`/`emit_say_std`.
- `src/runtime.rs` — `QW_KERNEL_HELPERS_RS`: Limine requests, COM1 port I/O, `qw_kernel_idle` (`hlt`).
- `tests/compiler_tests.rs` — `test_os_freestanding_codegen`.
- `examples/kernel.qw` — demo kernel.
- `templates/kernel/**` — kernel template crate (Cargo.toml, .cargo/config.toml, linker.ld,
  limine.cfg, main.rs, README).
- `AGENTS.md` — added the `--os` section.
