# QW Kernel Template

A freestanding (`no_std`) kernel project for the QW language. It compiles your
QW code into a bare-metal x86_64 kernel image that boots via the
[Limine](https://limine-bootloader.org/) bootloader.

## How to use

1. Write your kernel in QW (see `../../examples/kernel.qw`).
2. Generate the Rust source:

   ```sh
   qw emit --os my_kernel.qw --strict > src/main.rs
   ```

3. Build for the bare-metal target:

   ```sh
   rustup target add x86_64-unknown-none
   cargo build --release --target x86_64-unknown-none
   ```

   The kernel image is `target/x86_64-unknown-none/release/qw-kernel`.

4. Boot it: put the image on a partition with the Limine binaries and the
   `limine.cfg` config (included here). See the Limine docs for the exact
   bootable-media steps.

## Layout

- `Cargo.toml` — no_std package, `panic = "abort"`.
- `linker.ld` — places the kernel at 1 MiB (standard bootloader load address).
- `limine.cfg` — Limine boot protocol config.
- `src/main.rs` — the QW-generated kernel (a minimal working one is included so
  the template builds out of the box).
