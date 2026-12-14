---
status: todo
priority: P1
milestone: alpha
area: Ownership
depends-on: ["[[Preserve loans from collection calls in the analyzer]]"]
tags: [native, ownership, collections, references]
---

# Mutate the stored entry through native collection calls

In [a direct call](../reviews/repros/alpha-borrowed/map-mutate-root.foreign.fa) and [an optional chain](../reviews/repros/alpha-borrowed/mutate.foreign.fa), the receiver of `bump()` is the [reference returned by getOrInsert](../../documentation/collections/maps.md#default-values). On `1a904fba1` native changes a temporary and prints `result 10 30` instead of Bun’s `result 11 31`. It destroys both temporaries in addition to the owned entries. Binding the reference with `use` first gives the correct result on both targets.

Mutating the borrowed result must update the stored slot, both on a hit and when inserting. Check other operations returning a collection reference, including direct calls and optional chains. Keep fresh method results owned. An unused default is released once on a hit, and each map value once at destruction.
