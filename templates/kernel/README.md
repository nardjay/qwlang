# QW Kernel Template

A freestanding (`no_std`) kernel project for the QW language. It compiles your
QW code into a bare-metal x86_64 ELF kernel for the
[Limine](https://limine-bootloader.org/) bootloader. It does not create an ISO
or disk image.

**Validation status:** the ELF build and boot instructions have not yet been
verified.

The current kernel backend supports numeric/boolean logic, functions, control flow,
and structs/enums composed of supported types. It can print string literals directly,
but does not yet support allocated strings, collections, closures, threads,
exception handling, or file/network/runtime builtins.

## How to use

1. Write your kernel in QW. Examples:
   - `../../examples/kernel.qw` — basic serial output and a loop.
   - `../../examples/kernel_math.qw` — functions, integer ranges, and math.
   - `../../examples/kernel_types.qw` — structs, enums, and `match`.
2. Generate the Rust source:

   ```sh
   qw emit --os my_kernel.qw --strict > src/main.rs
   ```

3. Build for the bare-metal target:

   ```sh
   rustup target add x86_64-unknown-none
   cargo build --release --target x86_64-unknown-none
   ```

   The kernel ELF is `target/x86_64-unknown-none/release/qw-kernel`.

4. To boot, create Limine boot media using the kernel ELF, Limine binaries, and
   the included `limine.cfg`. Name the kernel file `qw-kernel` to match
   `KERNEL_PATH`. The QW compiler does not yet package that media. For QEMU,
   use a serial console (for example, `-serial stdio`) to see kernel output.

## Layout

- `Cargo.toml` — no_std package, `panic = "abort"`.
- `.cargo/config.toml` — selects the bare-metal target and linker script.
- `linker.ld` — places the kernel at 1 MiB and retains Limine request sections.
- `limine.cfg` — Limine boot protocol config.
- `src/main.rs` — a minimal UART kernel with Limine base-revision requests.
