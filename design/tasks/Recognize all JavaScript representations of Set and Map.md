---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, unions, generics]
---

# Recognize all JavaScript representations of Set and Map

In [the collection example](../reviews/repros/alpha-transport/collections.fa), native prints `true false true false` for both collections and `false true false true` for the record. At `1a904fba1` Bun treats both collections created in generic functions as records with a `size` property.

The test must recognize each representation of the same collection kind independently of where it was constructed. Preserve lookup and copying, both `is` and `when`, and the distinct pool, columnar and record alternatives. Avoid reading arbitrary instance properties such as `constructor`.

Use the same calls with both orders of the union and with `when` branches in either order. Return 1 from the collection branch and 2 from the record branch. On `13a1a2b7c` the Bun, Node and web builds choose 2 for both generic results. The concrete collections still give 1 and the records give 2. Require 1 for both generic results too. Check growing collections, an absent optional, a record with its own `constructor` field, an effectful subject evaluated once, and a pool that must stay distinct from a set.
