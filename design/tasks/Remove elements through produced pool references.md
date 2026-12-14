---
status: backlog
priority: Non classée
area: Collections
tags:
  - references
  - native
  - collections
---

# Remove elements through produced pool references

**Native removal through produced pool references.**
`Pool`/`Columnar` deletion and take currently ask for a stored place; a builtin `add` result is rejected even though it designates an existing slot. Reproduction: `packages/cli/tests/programs/pool-direct-reference-removal.fa` (equal scalar values, forwarded user references, Columnar and a mixed scalar/object union). Reuse the reference producer's slot rather than evaluating its loaded value; include grouped/throwing/control-flow producers, single evaluation, owner links, and early exits. `lower/pools.rs::element_address` still has only a pointer/error result, while `pool_reference` and the general reference paths own the producer logic. This existing native gap is explicit in all three LLVM ratchets; the JavaScript slot fix is retained.

[Patterns, native collections and arithmetic](../todo.md#Patterns,%20native%20collections%20and%20arithmetic)
