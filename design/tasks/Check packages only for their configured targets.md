---
status: todo
priority: P1
milestone: alpha
area: CLI
depends-on: ["[[Track target widths when resolving C integer types]]", "[[Track target bounds in compile-time arithmetic]]"]
tags: [cli, checks, diagnostics, javascript, native, wasm]
---

# Check packages only for their configured targets

Configure a package with `targets = ["native"]`. In its entry put `let n: Integer = "x"` and `console.log(n)` in the Bun arm of `@if std.build.target is "bun"`, and print 2 otherwise. On `1a904fba1` the native build succeeds. With either pipeline `fa check` reports `E-TYPE-1` from the Bun arm. A wasm-only configuration has the same problem.

Follow the [configured targets](../../documentation/architecture/overview.md) for all diagnostics, including the initial analysis. Adding Bun must report its error once. Changing target order must preserve locations and target attribution in text and JSON. Check package and workspace paths, compile-time tests and fixes. Preserve standalone defaults, common diagnostics and reuse for independent modules.

Changing the first target can also change the result of a later type check or compile-time call. Include both orders of native and wasm with a platform-sized integer and both orders of native and web with compile-time arithmetic.
