---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - codegen
  - javascript
---

# Lower none-only blocks on LLVM targets

**`do` blocks whose only value is `none` on the LLVM targets (night integration, 2026-11-17).**
`let result: Integer? = do { …; none }` is refused natively: "a value of type `Void` is not supported by the native backend yet" (the block's own type is `Void`, not the annotated optional; `if … { 1 } else { none }` works). T-DO-4, un-pended by `analyzer/pending-a`, is listed in the three `codegen-llvm/tests/expected-skips/*.txt`; it passes at compile time and on Bun, Node and web. Lower the block at the type of its destination, then remove the three entries (and check whether `comptime/for-per-item.fa`'s `Void` entry on wasm and freestanding is the same gap).

[3. Completeness](../todo.md#3.%20Completeness)
