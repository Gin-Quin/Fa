---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, parameters]
---

# Prevent replacement of ordinary parameters through aliases

[Replace an ordinary parameter through a local alias](../reviews/repros/alpha-projections/replace-formal.fa). At `8cf0cddbc` both checker paths accept it. Bun, Node and native O0 and O3 print 12. Replacing the parameter directly gets `EFF006`.

Enforce the [parameter rule](../../documentation/functions/defining-functions.md#mutating-parameters) on every name for the same destination, including a method receiver. Preserve legal interior writes, rebinding a local reference and replacing an exact element through a dependent reference. Check branches that choose between a whole parameter and an interior slot.
