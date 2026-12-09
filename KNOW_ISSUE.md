# Known Issues

Status as of QW v4.3.0 plus the unreleased changes in `CHANGELOG.md`. This file
tracks unresolved limitations and fixes whose regression tests have not yet been
run successfully. Fully verified fixes are removed from this list.

| ID | Severity | Issue | Status |
| --- | --- | --- | --- |
| D7 | Moderate | JSON-RPC fields must be parsed structurally, not by substring search | Structured parser test passes; full protocol/response validation pending |
| N2 | Minor | Closures require explicit function types (`fn(T) -> R`) | Documented language limitation |
| N3 | Minor | Module export and bare-call behavior is not fully controlled | `private fn` is supported; public functions remain callable without a module prefix |
| N4 | Minor | HTTPS requests require `curl` on `PATH` | Documented runtime dependency |
| N5 | Minor | LSP navigation features are missing | No go-to-definition, find-references, or rename support |
| N6 | Minor | Empty lists in strict mode need a type annotation | Documented language limitation |

## Pending validation

- **D7**: the structured JSON parser test passes, and `scripts/test-lsp-client.js`
  (9 checks) exercises a real client. Protocol-level edge cases (batched requests,
  unknown notification methods) are still unvalidated.
- **M4** (`http_serve_body`) and **N1** (nested quotes in interpolation) are verified
  by `test_http_serve_body_passes_request_body_to_handler` and
  `test_interpolation_scanner_handles_nested_and_escaped_quotes`. M5 (imported
  `const` namespacing) is verified by `test_imported_constants_are_namespaced` and
  `test_consts_reference_module_globals`, so all three left the table above.

Note: `test_lsp_hover_completion_and_diagnostics` used to send the document text with
raw newlines inside a JSON string, which is invalid JSON; the server correctly answered
`-32700 ParseError` and dropped the `didOpen`. The fixture now escapes the text.

## OS / freestanding mode (`--os`)

Stage 0 emits a `no_std` kernel with a COM1 serial driver, Limine request markers
and a `hlt` idle loop. `qw build --os` links a loadable ELF: `.limine_requests`
sits at the 1 MiB load address and the base-revision request is present in the
image (verified by parsing the section table of a built kernel). Stages 1–3 in
`OS_ROADMAP.md` are not implemented (raw pointers, volatile I/O as QW builtins,
allocator, interrupts, VGA, generics, atomics). The kernel ELF has **not** been
booted in QEMU or on hardware, so Limine acceptance is still unproven. Building
requires the `x86_64-unknown-none` Rust target.
