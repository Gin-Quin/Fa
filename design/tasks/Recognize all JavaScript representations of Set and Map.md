---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, unions, generics]
---

# Recognize all JavaScript representations of Set and Map

In [the collection example](../reviews/repros/alpha-transport/collections.fa), native prints `true false true false` for both collections and `false true false true` for the record. At `1a904fba1` Bun treats both collections created in generic functions as records with a `size` property.

The test must recognize each representation of the same collection kind independently of where it was constructed. Preserve lookup and copying, both `is` and `when`, and the distinct pool, columnar and record alternatives. Avoid reading arbitrary instance properties such as `constructor`.
