---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, functions]
ids: []
depends-on:
  - "[[Store arrays and bytes natively]]"
---

# Call function values natively

Generate [closures](../native-code.md#closures) and calls through a function value.

## Scope

- Environments, captures by copy, move and borrow, and their release
- Status of a call that can pass a [forwarded failure](../../conformance/ir/level-3/forward.ir)
- `gather` for [variadic arguments](../../conformance/ir/level-3/variadic.ir)
- A counted scalar lent from storage that the callee can change
