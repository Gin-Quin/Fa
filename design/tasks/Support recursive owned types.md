---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-3, types, ownership, ir]
ids: []
depends-on:
  - "[[Analyze copies and moves in the IR]]"
---

# Support recursive owned types

## Acceptance

- Distinguish [recursive values](../../documentation/advanced/memory-management.md#recursive-types) with a finite construction from declarations that cannot hold a value. Include generic types and union payloads.
- Represent recursive paths without infinitely expanding a type. Exercise construction, matching, copying, moving and cleanup in both engines.

## Result

A type that contains itself has [one entry in a layout table](../intermediate-representation.md#recursive-types). A declaration with [no finite value](../checker.md#recursive-types) gives `MEM001`.

- [Generic](../../conformance/level-3/recursive/generic.fa), [mutual](../../conformance/level-3/recursive/mutual.fa) and [tagged](../../conformance/level-3/recursive/tree.fa) types.
- [Lists](../../conformance/level-3/recursive/list.fa) are built, matched, copied, borrowed and moved on both engines.
- A list of [50,000 resources](../../conformance/level-3/destroy/deep.foreign.fa) is destroyed without using the stack of the engine. A [deep value](../../conformance/level-3/recursive/deep.fa) is copied and compared the same way.
