---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-3, ir, ownership, interpreter, javascript]
ids: []
depends-on:
  - "[[Define incremental compilation boundaries]]"
---

# Represent ownership and cleanup in the IR

## Acceptance

- Add the [level 3 operands and statements](../intermediate-representation.md#6-what-the-later-levels-add) for copies, moves, borrows and destruction. Make parameter ownership, reference owners and conditional cleanup explicit.
- Distinguish the [ownership contract at a call](../incremental-compilation.md#what-crosses-a-module-boundary) from moves and cleanup flags local to the body. Exercise a call across files.
- Round-trip valid programs through the text format. Reject invalid uses in the validator. Exercise the same hand-written IR in the interpreter and both JavaScript styles.
