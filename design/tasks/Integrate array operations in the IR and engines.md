---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, integration, arrays, ir, interpreter, javascript]
ids: ["20a"]
---

# Integrate array operations in the IR and engines

Review `aed8b19c0` and `8a25d8d05` on `slice-20a`. This change covers [array operations](../../documentation/collections/arrays.md#adding-and-removing-items) on proven indices in the IR. Source calls and slice syntax have their own tasks.

## Acceptance

- Validate `push`, `insert`, `delete`, `take`, `pop` and `slice`. Cover an empty pop and mutations on each side of a slice copy.
- Preserve memory accounting in the interpreter and copy semantics in both JavaScript styles. Check shared IR and printer changes against the UTF-16 work.
- Run `just test` after integration, including the new IR programs and invalid cases.

## Result

`1c51153d2`

The checker-independent [array programs](../../conformance/ir/level-1/) and memory tests pass. The source operations have separate tasks.
