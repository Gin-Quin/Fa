---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-1, integration, arrays, checker, lowering]
ids: ["18b2"]
---

# Integrate array writes

Review `9d022d915` on `slice-18b2`. At the [21 December review](../journal.md#2026-12-21), the index already contained the full change on top of `a8acd0c91`. Compare with the index before applying any patch. Keep the contracts draft separate.

## Acceptance

- Proven writes require a mutable destination. A negative index counts from the end, and an empty literal takes its item type from context.
- Run the seven added [array programs](../../conformance/level-1/arrays/). Check that an index runs once before the assigned value and a copy survives a write.
- Keep unproven accesses outside this slice. Review the [lowering examples](../../packages/lowering/tests/programs/) and run `just test` on the integrated tree.

## Result

`9eced2176`

The staged change matched the reviewed branch. Array writes, copies, negative offsets and contextual empty literals pass the conformance suite.
