---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, checks, flow, references, optionals]
---

# Keep field refinements within the declared view

[Read a hidden field through a narrower alias](../reviews/repros/alpha-projections/declared-view.fa). Both package checks at `8cf0cddbc` allow `alias.slot.hidden` if `box.slot` is proved present before testing `alias.slot`. They give `E-OBJ-5` when only the alias is tested. The underlying record has both fields, but the declared type of the alias offers only `public`.

Respect the [declared view](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) in tests, reads, branch selection and repeated checks. Require `E-OBJ-5` with the local guard in either order. Preserve access to `public` and to both fields through the wider name after its own guard. Check grouping, method visibility, alternatives, nested fields and fresh versus updated analysis. Cover an optional receiver again when [storage projections](Invalidate%20stale%20field%20facts%20after%20record%20writes.md) change.
