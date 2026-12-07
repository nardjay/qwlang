# QW Bugs, Fixes & Improvements

> **Status:** Static-inspection report and remediation plan  
> **Repository:** `nardjay/qwlang`  
> **Reviewed baseline:** Selected repository source files inspected on 2026-12-07  
> **Verification:** Findings have not been reproduced by executing QW or its test suite. Treat suspected defects as reproduction targets until regression tests confirm them.

This document separates likely defects from known capability limitations and longer-term improvements. Fix correctness issues before adding more language features.

---

## 1. Priority summary

| Priority | Area | Finding | Recommended action |
|---|---|---|---|
| P0 | LSP protocol | Request ID extraction appears to match quoted string IDs only and falls back to `1` | Preserve numeric and string JSON-RPC IDs |
| P0 | HTTP client | Response separator/body offset handling is inconsistent with CRLF framing | Parse headers and body using correct byte offsets |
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

### 2.1 LSP request ID extraction

**File:** `src/lsp.rs` — `request_id`

The current lookup searches for `"id":"`, which matches a quoted string ID but not a numeric JSON-RPC ID such as `"id": 12`. When no match is found, the function falls back to `1`.

**Possible impact**
- Responses to numeric-ID requests can carry the wrong ID.
- An editor client may not associate a response with its original request.
- Multiple requests can appear to share the same response ID.

**Fix**
- Parse the complete JSON-RPC message.
- Preserve the ID as its original JSON value (number or string).
- Do not invent a fallback ID for a message that has no ID.
- Distinguish requests, notifications, and responses.

**Regression tests**
- Numeric ID: `{"jsonrpc":"2.0","id":12,"method":"initialize","params":{}}`
- String ID: `{"jsonrpc":"2.0","id":"abc","method":"initialize","params":{}}`
- Notification with no ID.
- IDs alongside nested objects and reordered JSON fields.
- Several requests in sequence; every response must retain its matching ID.

### 2.2 HTTP client response parsing

**File:** `src/runtime.rs` — HTTP response handling

The implementation searches for an LF-only blank-line separator (`\n\n`) and then advances by four bytes. Standard HTTP/1.x messages use CRLF line endings, with a header/body separator of `\r\n\r\n`. If an LF-only separator is found, advancing four bytes also skips too far.

**Possible impact**
- Response headers may be returned as part of the body.
- The first bytes of a response body may be dropped.
- Behavior may differ between servers depending on line endings.

**Fix**
- Parse the response as bytes.
- Find the complete header terminator (`\r\n\r\n`); if LF-only responses are intentionally supported, handle that as a separate explicit case.
- Compute the body start from the actual separator length.
- Keep header parsing separate from body decoding.
- Handle incomplete reads and read errors instead of silently treating every response as complete.

**Regression tests**
- CRLF response with a non-empty body.
- LF-only response if intentionally supported.
- Empty body.
- Body beginning with whitespace or newline bytes.
- Response headers whose values contain colons.
- Connection closes before a complete response.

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
| Dictionary types | `dict[K, V]` annotations are not enforced | Add key/value type checking |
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
- [ ] Fix LSP request ID handling.
- [ ] Fix HTTP response parsing.
- [ ] Pass HTTP request bodies to handlers.
- [ ] Add protocol and HTTP regression tests.

### Phase 2 — Compiler correctness
- [ ] Audit module namespace resolution.
- [ ] Add imported struct/enum/function integration tests.
- [ ] Fix interpolation escape handling.
- [ ] Validate project names and generated files.

### Phase 3 — Editor reliability
- [ ] Fix stale symbol-table behavior.
- [ ] Fix nested-call signature help.
- [ ] Implement proper JSON-RPC parsing.
- [ ] Implement UTF-16 position conversion and robust URI decoding.

### Phase 4 — Type system and developer experience
- [ ] Enforce dictionary key/value annotations.
- [ ] Improve diagnostics without flooding the editor.
- [ ] Add go-to-definition, find references, and rename.
- [ ] Evaluate incremental compilation and build caching.

---

## 6. Verification record

| Item | Status |
|---|---|
| Source files inspected | Yes, selected files |
| Findings reproduced by running QW | No |
| Compiler/test suite executed | No |
| Windows/Linux cross-platform tests executed | No |
| Fixes implemented by this report | No |

This file is a review and work plan. It does not claim that any source-code fix has already been applied.

**Guiding rule:** prioritize correctness, clear diagnostics, and reproducible tests over adding more syntax or features.
