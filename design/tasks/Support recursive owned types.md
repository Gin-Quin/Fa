---
status: blocked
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
