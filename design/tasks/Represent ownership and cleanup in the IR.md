---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-3, ir, ownership, interpreter, javascript]
ids: []
depends-on:
  - "[[Require explicit module paths]]"
---

# Represent ownership and cleanup in the IR

## Acceptance

- Add the [level 3 operands and statements](../intermediate-representation.md#6-what-the-later-levels-add) for copies, moves, borrows and destruction. Make parameter ownership, reference owners and conditional cleanup explicit.
- Distinguish the [ownership contract at a call](../incremental-compilation.md#what-crosses-a-module-boundary) from moves and cleanup flags local to the body. Exercise a call across files.
- Round-trip valid programs through the text format. Reject invalid uses in the validator. Exercise the same hand-written IR in the interpreter and both JavaScript styles.

## Result

[IR ownership](../intermediate-representation.md#ownership-and-cleanup) is explicit on parameters and function values. The [cross-file case](../../conformance/ir/level-3/ownership.ir) transfers a value by indirect call. Other [hand-written programs](../../conformance/ir/level-3/) exercise borrows, optional locations, reseating and conditional cleanup after failure. The [validator](../../packages/ir/src/validation/ownership.rs) checks those operations and follows consumed locals through branches, handlers and loops.

[Move selection](Analyze%20copies%20and%20moves%20in%20the%20IR.md) and [inserting cleanup](Run%20destructors%20on%20each%20scope%20exit.md) are separate tasks. See the [verification record](../journal.md#level-3-ownership-and-local-references).
