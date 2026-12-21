---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, errors, checker, lowering]
ids: ["18b3"]
depends-on: ["[[Integrate array writes]]", "[[Handle failing integer operations and conversions]]", "[[Integrate numeric constants and float methods]]"]
---

# Handle unproven array indices and get

Use [smart bound checks](../../documentation/collections/arrays.md#smart-bound-checks) on reads and assignments. Reuse the built-in member lookup for `get` and the failure path from slice 16 for `IndexError`.

## Acceptance

- Cover positive, negative and unknown signs, the empty array and nested places. A proven access stays direct. A certainly invalid subscript keeps its diagnostic.
- Compare `get` returning `none` with an uncertain subscript reporting `index` and `length`. Evaluate the destination and index once and check effects on a failed assignment.

## Result

`ee4e0f1f4`

[Reads](../../conformance/level-1/arrays/checked-indices.fa), [nested writes](../../conformance/level-1/arrays/checked-writes.fa) and [receiver order](../../conformance/level-1/arrays/receiver-before-index.fa) agree on the interpreter and both JavaScript styles. A known miss through `get` also works with `??`.
