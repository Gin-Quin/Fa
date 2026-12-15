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

# Preserve loans from collection calls in the analyzer

The [optional map lookup](../reviews/repros/alpha-borrowed/own-insert.foreign.fa) assigns a unique resource to `let kept` through `groups.get(0)?.getOrInsert(...)`. On `1a904fba1` Bun and native both print `drop 10` twice. With `groups[0].getOrInsert(...)` the analyzer correctly reports `MEM002`.

[`getOrInsert` returns a reference](../../documentation/collections/maps.md#default-values). Refuse taking a unique value out of the map on either path. Keep a [borrowed argument](Preserve%20borrowed%20optional%20lookup%20owners.md) valid. Check both existing and inserted keys, and preserve user methods returning an owned value.

[Pool insertion](../reviews/repros/alpha-borrowed/pool-own.foreign.fa) shows the same problem with `groups.get(0)?.add(...)`. On both targets the assignment destroys resource 30 twice. The direct form `groups[0].add(...)` gets `MEM002`. [Pool.add lends the stored slot](../../documentation/collections/pools.md). Ownership must follow the return contract of the resolved operation through an optional call, independent of the collection or method name.

A guard can skip evaluation but cannot turn a borrowed result into owned data. Apply the same rule to a temporary collection, even when it has no named place. A fresh value returned by a user method remains owned.

Keep every possible origin of a loan live through its borrowing use. In [a later mutation](../reviews/repros/alpha-borrowed/held.foreign.fa), the outer call still needs the element when its owner is deleted. Refuse the invalidating call with `REF013`, as for the direct operand. On `1a904fba1` the optional call passes checking and an implicit native copy masks the error. Check aliases, overlapping arguments, pattern bindings and distinct stable keys. Preserve explicit copies. Knowing which places might be borrowed does not imply the address can be used to bind a reference.

[Bind a fresh insertion to a mutable variable](../reviews/repros/alpha-borrowed/pool-saved.fa). The checker gives `WCL002`, which says the variable receives a copy. Changing `saved.code` to 7 must leave the stored point at 42. On `723e1a46f` Bun, Node and the web build print 7, while native O0 and O3 print 42. With `use saved` the mutation must reach the slot. Check the loan at the call result separately from [copying an item into a pool](Keep%20copied%20JavaScript%20pool%20items%20independent.md).

[Insert the result of one pool insertion into a second pool](../reviews/repros/alpha-replacement/reinsert.fa). The outer call receives a reference to the stored point. Mutating the first point must leave the second at 42. On `723e1a46f`, the JavaScript builds change both points to 7, while native O0 and O3 keep the second at 42. Check a borrowed argument, a copied binding and a second insertion against the same result contract.

[Store an array containing an insertion result in a new map entry](../reviews/repros/alpha-replacement/store-lookup.fa). On `a5756760d` changing the array item also changes the original pool item from 42 to 43 on Bun, Node and web. Preserve 42 in the pool and show 43 in the map, as on native at O0 and O3. Compare a missing key with an existing key and a named intermediate reference.
