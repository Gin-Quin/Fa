---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags:
  - ownership
  - references
  - collections
  - native
  - javascript
---

# Reject moves from optional collection references

The [optional map lookup](../reviews/repros/alpha-borrowed/own-insert.foreign.fa) assigns a unique resource to `let kept` through `groups.get(0)?.getOrInsert(...)`. On `1a904fba1` Bun and native both print `drop 10` twice. With `groups[0].getOrInsert(...)` the analyzer correctly reports `MEM002`.

[`getOrInsert` returns a reference](../../documentation/collections/maps.md#default-values). Refuse taking a unique value out of the map on either path. Keep a [borrowed argument](Preserve%20borrowed%20optional%20lookup%20owners.md) valid. Check both existing and inserted keys, and preserve user methods returning an owned value.

[Pool insertion](../reviews/repros/alpha-borrowed/pool-own.foreign.fa) shows the same problem with `groups.get(0)?.add(...)`. On both targets the assignment destroys resource 30 twice. The direct form `groups[0].add(...)` gets `MEM002`. [Pool.add lends the stored slot](../../documentation/collections/pools.md). Ownership must follow the return contract of the resolved operation through an optional call, independent of the collection or method name.
