---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, comptime, integers, javascript, native]
---

# Track target bounds in compile-time arithmetic

Define `function double = (x: Integer): Integer => x * 2` and `export namespace = { static huge = @double(9007199254740000) }` in a library module. On `1a904fba1` native and wasm builds succeed, while Bun and web builds give `META013`. Switching from native to Bun with the pipeline's previous report reuses the successful evaluation. Switching in reverse retains the error. The module does not record that the [integer bound](../../packages/analyzer/src/comptime/lower.rs) depends on the target.

Carry the input of evaluated target-sensitive operations into the consuming analysis, including failure, imported functions and cached evaluations. Check both directions with fresh and reused sessions. Keep independent and fixed-range evaluations reusable. Cover direct and indirect evaluation, an in-range result and explicit wide integers.

The bound also affects caught conversions. Convert a `UInt64` holding 9007199254740992 with `Integer(x) catch _ => 0` at compile time. The result is zero for Bun and nonzero for wasm. Selecting a worker only for the nonzero case lets both checks miss `CONC010` on `1a904fba1`. Reversing the condition can give a spurious error in the default check even when both builds succeed.
