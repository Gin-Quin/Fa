---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, checks, foreign, native, wasm]
---

# Track target widths when resolving C integer types

In a library module, import `c` from `std.c` and declare `export function = (): c.SizeT => 4294967296`. Call it from the entry in a package targeting native and wasm. On `1a904fba1` both check pipelines succeed. A native build succeeds, but a wasm build gives `E-NUM-6` because [the result type](../../documentation/advanced/foreign-code.md) is 32 bits on wasm. Reusing the module across a target change keeps the old type and diagnostics in either direction.

Record the target input at the [type resolution](../../packages/analyzer/src/check/foreign.rs) shared by all platform-sized integers. The same issue occurs for `Long`, `SSizeT`, `PtrDiffT` and `IntPtrT` with 2147483648, and for `UnsignedLong` and `UIntPtrT` with 4294967296. In each case one less fits on both targets. Preserve reuse for fixed widths. Check the type even where the value fits, through aliases, imports and a change of target with and without an edit.

This changes control flow as well as range diagnostics. In a Bun and wasm package, use a local alias of `c.SizeT` in a type test inside a compile-time function. Pass 4294967296 in `UInt64 | UInt32 | String`. Select a worker in the wasm arm only. On `1a904fba1` both checks can pass while the wasm build reports `CONC010`. Selecting it only for Bun can give a false `CONC010` in the default check.
