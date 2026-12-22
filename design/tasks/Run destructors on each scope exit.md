---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-3, ownership, ir, tests]
ids: []
depends-on:
  - "[[Analyze copies and moves in the IR]]"
---

# Run destructors on each scope exit

## Acceptance

- Check [`destroy` declarations](../../documentation/advanced/foreign-code.md#releasing-c-resources) and bind the destructor of the written type. Insert cleanup according to [value lifetimes](../../documentation/advanced/memory-management.md#lifetimes-and-destruction).
- Compare destruction order for temporaries, replaced values, collections and module values. Exercise fallthrough, return, failure, handlers, `break` and `continue`. Check conditional and partial moves for missed or repeated destruction.
