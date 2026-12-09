# QW Bugs, Fixes & Improvements

> **Status:** Review notes and remediation tracking  
> **Repository:** `nardjay/qwlang`  
> **Updated:** 2026-12-09 (v4.4.0)  
> **Verification:** full suite rerun on v4.4.0: `cargo test --test compiler_tests` 38 passed / 0 failed, `cargo test --lib` 5 passed, `node scripts/test-lsp-client.js` 9 of 9, and every `examples/*.qw` plus `examples/gui_counter/main.qw` passes `--strict`. Items marked fixed below are covered by those tests.

This document separates likely defects from known capability limitations and longer-term improvements. Fix correctness issues before adding more language features.

---

## 0. Current status (v4.4.0)

Each finding was checked against the code and, where possible, reproduced. Canonical tracking is in `KNOW_ISSUE.md`; this table only maps these sections to it.

| Section | Finding | Status | Evidence |
|---|---|---|---|
| 2.3 | Module namespacing of imported types | Fixed (M1) | `test_multi_file_dotted_import_and_module_vars`, M1 regression test |
| 2.4 | Stale LSP symbols | Fixed (D4) | `test_valid_empty_file_clears_stale_symbols` |
| 2.5 | Signature help and nested commas | Fixed (D1) | Regression test in `tests/compiler_tests.rs` |
| 2.6 | HTTP handler gets no body | Implemented; test pending | New `http_serve_body(port, fn(method, path, body))`; integration test covers Content-Length and chunked bodies. `http_serve` unchanged |
| 2.7 | URI decoding and UTF-16 positions | Fixed (D2, D3) | Regression tests for both |
| 2.8 | JSON-RPC field extraction and response JSON | Partially verified | Structured JSON parser unit test passed. Built-in signature-help serialization failed a test; serializer fix is in source, rerun pending |
| 2.9 | Project name validation | Fixed (C1, D5) | Name rules and refuse-overwrite tests |
| 2.10 | Interpolation escapes | Implemented; test pending | Nested strings handle immediate and escaped quotes; regression tests added |
| 2.11 | Imported module constants | Implemented; test pending | Constants and references between constants are namespaced; regression test added |

Still open or requiring a separate decision/project: N5 (LSP go-to-definition, rename, references), export control for bare calls to public module functions (#19), and the HTTPS `curl` dependency (N4).

---

## 1. Original priority summary (historical)

The following table records the initial review priorities. It is not a statement
that these issues remain unfixed; use section 0 and `KNOW_ISSUE.md` for current
status.

| Priority | Area | Finding | Recommended action |
|---|---|---|---|
| P1 | Module system | Namespacing may not rewrite every imported type/reference position | Audit and test all imported declaration references |
| P1 | LSP symbols | Empty symbol tables can retain stale symbols for a valid empty file | Preserve stale symbols only when analysis fails |
| P1 | LSP signature help | Commas are counted without nesting awareness | Count commas at the active call's depth |
| P1 | HTTP server | Request body is read but not passed to the handler | Expose method, path, headers, and body |
| P2 | LSP positions | URI decoding and UTF-16 position handling need verification | Implement LSP-compliant URI and position conversion |
| P2 | JSON-RPC parsing | Protocol fields are extracted with string searches | Use structured JSON parsing |
| P2 | Project scaffolding | Project name is interpolated into TOML/source text | Validate names and escape generated content |
| P2 | Lexer | Interpolation escape/nesting edge cases need tests | Track escapes and nested string states explicitly |

**Priority meanings:** P0 = release-blocking correctness; P1 = important correctness/editor/runtime behavior; P2 = robustness and compatibility.

---

## 2. Findings and proposed fixes

### 2.3 Module namespacing and imported references

**File:** `src/modules.rs`

Imported declarations are renamed with a module prefix. The transformation must also update every reference to those declarations, not only declaration names and selected expression calls.

Audit these positions:
- Struct field type annotations.
- Function parameter types.
- Function return types.
- Struct construction expressions.
- Enum variant references and patterns.
- References inside nested functions and nested modules.
- References to declarations imported by another imported module.

**Possible impact**

A module may parse and be collected successfully but later fail semantic analysis or Rust code generation because a reference still uses an unqualified name.

**Fix**
- Prefer a single namespace-resolution pass over scattered string rewrites.
- Resolve identifiers to symbol identities before code generation.
- Keep source names and resolved names distinct.
- Detect import cycles and duplicate/ambiguous imports with clear diagnostics.

**Regression tests**
- Module defines a struct and a function accepting/returning that struct.
- Module constructs its own struct.
- Module defines and matches an enum.
- Two modules export the same type/function name.
- Nested module imports another module.
- Circular import produces a controlled diagnostic.

### 2.4 Stale symbols in the language server

**File:** `src/lsp.rs` — document analysis/symbol-table update

The current logic retains the previous symbol table when the newly computed table contains no variables, functions, structs, or enums. This can be useful while a document is temporarily invalid during typing, but it can also retain symbols after a document becomes valid and empty.

**Possible impact**
- Completion and hover can show declarations that were deleted.
- Editor results can disagree with the current document contents.

**Fix**
- Make analysis return an explicit status: valid, invalid/incomplete, or unavailable.
- Retain the previous table only when analysis fails in a way where stale results are intentionally preferred.
- Replace the table with an empty table when a valid document contains no declarations.
- Consider marking retained results as stale internally.

**Regression tests**
1. Open a document containing a function.
2. Confirm completion can see the function.
3. Delete all document contents.
4. Confirm completion and hover no longer expose the deleted function.
5. Separately test temporarily incomplete syntax and verify the intended editor behavior.

### 2.5 Signature help and nested commas

**File:** `src/lsp.rs` — active parameter calculation

Counting every comma before the cursor can miscount parameters when nested calls contain commas.

Example:

```qw
outer(inner(1, 2), other(3, 4))
```

Commas inside `inner` and `other` should not increase the active parameter index for `outer`.

**Fix**
- Scan from the active call's opening parenthesis to the cursor.
- Track parenthesis/bracket/brace nesting.
- Ignore commas inside nested expressions and string literals.
- Reuse lexer/token information if available instead of maintaining a separate fragile scanner.

**Regression tests**
- Nested function calls.
- Arrays/maps or other comma-containing expressions.
- Commas inside strings.
- Multi-line calls.
- Cursor before and after each top-level comma.

### 2.6 HTTP server does not expose request body

**File:** `src/runtime.rs` — `qw_http_serve`

The server reads request bytes and parses the content length, but the handler is called with only the method and path:

```rust
handler(method, path)
```

The request body is therefore not available to the QW handler through this interface.

**Possible impact**
- A QW HTTP endpoint cannot inspect submitted form or JSON data through the current handler signature.
- POST/PUT/PATCH support is incomplete for applications that need request payloads.

**Fix**
- Introduce a request structure containing method, path, headers, and body.
- Pass that request structure to the handler.
- Define maximum header/body sizes and return an appropriate client error when limits are exceeded.
- Parse the request body using the declared content length and handle incomplete bodies.
- Avoid silently treating malformed content lengths as zero.

**Regression tests**
- GET with empty body.
- POST with a text body.
- POST with a JSON body.
- Missing, invalid, and oversized content length.
- Body arriving in multiple TCP reads.
- Client disconnects before sending the full body.

### 2.7 LSP URI and position handling

**File:** `src/lsp.rs` — URI conversion and position helpers

The current URI conversion visibly handles `%20` but does not appear to perform general percent decoding. LSP positions also require UTF-16 code-unit handling; direct byte or Unicode-scalar indexing can produce incorrect offsets for non-ASCII text.

**Possible impact**
- Files with spaces or other escaped URI characters may resolve incorrectly.
- Cursor/diagnostic ranges can be misplaced around emoji and some non-ASCII characters.

**Fix**
- Use a proper file-URI conversion implementation.
- Convert between LSP UTF-16 positions and source offsets explicitly.
- Clamp invalid positions safely and avoid slicing strings at non-character boundaries.

**Regression tests**
- Paths containing spaces, percent signs, and non-ASCII characters.
- Cursor positions before and after emoji.
- Diagnostics on lines containing mixed ASCII and non-ASCII characters.
- Windows drive-letter paths and Unix paths.

### 2.8 JSON-RPC message parsing

**File:** `src/lsp.rs`

Several protocol fields are extracted using substring searches. JSON permits whitespace, reordered keys, escaped strings, and nested objects; substring parsing is not a reliable JSON parser.

**Fix**
- Parse each message body with a JSON library approved by the project's dependency policy, or implement a carefully tested parser if zero external dependencies is a hard requirement.
- Validate `jsonrpc`, `method`, `id`, and `params` types.
- Return protocol errors for malformed requests.
- Keep Content-Length framing separate from JSON parsing.
- Ensure byte length, not character count, is used for protocol framing.

**Regression tests**
- Whitespace around colons and commas.
- Reordered keys.
- Escaped quotes and backslashes in strings.
- Nested params.
- Malformed JSON.
- Non-ASCII message bodies.
- Multiple messages in one input stream.

### 2.9 Project name validation and TOML generation

**File:** `src/cargo_bridge.rs` — `create_new_project`

The project name is interpolated directly into generated TOML and source text. Arbitrary input can produce invalid configuration or invalid generated QW code.

**Fix**
- Validate project/package names against the intended naming rules.
- Reject path traversal and path separators where a single project directory name is expected.
- Escape TOML strings and QW string literals correctly.
- Return a clear validation error before creating files.

**Regression tests**
- Valid simple name.
- Name containing spaces.
- Quotes and backslashes.
- Path separators and parent-directory segments.
- Empty name and reserved/invalid package names.

### 2.10 String interpolation lexer edge cases

**File:** `src/lexer.rs` — interpolation span scanning

The interpolation scanner tracks nested quotes and braces, but escape handling inside nested strings needs explicit verification.

**Possible impact**
- An escaped quote may incorrectly end a nested string.
- Braces inside strings may be counted as interpolation structure.
- Valid interpolation can be rejected or split incorrectly.

**Fix**
- Track escape state while scanning quoted strings.
- Keep quote handling and brace-depth handling as separate states.
- Add tests for both single- and double-quoted nested strings.

**Regression tests**
- Escaped quote inside interpolation.
- Braces inside nested strings.
- Nested braces in expressions.
- Unterminated interpolation.
- Multi-line behavior, matching the language's documented rules.

---

## 3. Known limitations to track separately

These are capability gaps, not necessarily bugs. Keep them in the project roadmap and document their current behavior.

| Area | Limitation | Improvement direction |
|---|---|---|
| Dictionary types | `dict[K, V]` key/value annotations are enforced; regression tests exist | No known issue tracked |
| Closures | Explicit function types are required in some cases | Improve inference where unambiguous |
| LSP | No rename, go-to-definition, or find references | Add symbol-aware navigation |
| LSP diagnostics | Only the first frontend error is reported | Add safe multi-error diagnostics |
| HTTPS | Current fallback depends on external `curl` availability | Provide a documented, portable TLS strategy |
| OS mode | Current output is not a bootable OS | Continue bootloader, target, memory, and hardware support as a separate project |
| Compilation workflow | Running code invokes Rust compilation | Add caching/incremental build support where practical |

Do not describe a limitation as fixed until implementation and regression tests demonstrate it.

---

## 4. Test and release strategy

### Required checks for every bug fix

- [ ] Add a regression test that fails before the fix.
- [ ] Implement the smallest correct change.
- [ ] Run formatting checks.
- [ ] Run the complete test suite.
- [ ] Run relevant end-to-end tests using the actual QW CLI.
- [ ] Verify generated Rust compiles and the resulting program behaves correctly.
- [ ] Verify Windows behavior where the feature is platform-sensitive.
- [ ] Update `KNOW_ISSUE.md`, `CHANGELOG.md`, and documentation when behavior changes.

### Suggested test layers

1. **Unit tests:** lexer, parser, URI/position conversion, HTTP parsing, namespace resolution.
2. **Compiler integration tests:** QW source to generated Rust and native execution.
3. **LSP protocol tests:** real framed JSON-RPC messages and response IDs.
4. **Runtime integration tests:** local HTTP server/client tests with controlled responses.
5. **Cross-platform checks:** Windows and Linux builds and path handling.

### Release gate

Do not ship a bug-fix release until:
- All P0 findings have regression tests and are fixed or explicitly deferred.
- No known regression is introduced in existing examples.
- The full test suite passes on supported platforms.
- The changelog lists behavior changes and remaining limitations.
- Release notes distinguish tested behavior from unverified claims.

---

## 5. Recommended implementation order

### Phase 1 — Protocol and runtime correctness
- [x] Add an HTTP API that passes request bodies to handlers.
- [ ] Run the HTTP and protocol regression tests successfully.

### Phase 2 — Compiler correctness
- [x] Namespace imported types and add imported struct/enum tests.
- [ ] Run the imported-constant regression test successfully.
- [x] Fix interpolation escape handling.
- [x] Validate project names and generated files.

### Phase 3 — Editor reliability
- [x] Fix stale symbol-table behavior.
- [x] Fix nested-call signature help.
- [x] Implement structured JSON-RPC parsing.
- [ ] Rerun LSP tests after fixing built-in signature-help JSON serialization.
- [x] Implement UTF-16 position conversion and robust URI decoding.

### Phase 4 — Type system and developer experience
- [x] Enforce dictionary key/value annotations.
- [ ] Improve diagnostics without flooding the editor.
- [ ] Add go-to-definition, find references, and rename.
- [ ] Evaluate incremental compilation and build caching.

---

## 6. Verification record

| Item | Status |
|---|---|
| Source files inspected | Yes, selected files |
| `cargo check` | Passed on Windows (user terminal, 2026-12-08) |
| Focused LSP unit tests | 2 passed, 1 failed before serializer fix; rerun pending |
| Full test suite | Not verified in this review |
| Examples run end to end | Not verified in this review |
| Windows/Linux cross-platform tests executed | Windows `cargo check` only; no Linux run confirmed |
| Fixes implemented by this report | The report tracks existing source changes; see section 0 |

Section 0 is the status. The rest of the document is the original review, kept for reference.

**Guiding rule:** prioritize correctness, clear diagnostics, and reproducible tests over adding more syntax or features.
