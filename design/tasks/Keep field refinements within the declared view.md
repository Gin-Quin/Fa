---
status: blocked
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Lower native field reads through narrower structural references]]"]
tags: [types, checks, flow, references, optionals]
---

# Keep field refinements within the declared view

[Read a hidden field through a narrower alias](../reviews/repros/alpha-projections/declared-view.fa). Both package checks at `8cf0cddbc` allow `alias.slot.hidden` if `box.slot` is proved present before testing `alias.slot`. They give `E-OBJ-5` when only the alias is tested. The underlying record has both fields, but the declared type of the alias offers only `public`.

Respect the [declared view](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) in tests, reads, branch selection and repeated checks. Require `E-OBJ-5` with the local guard in either order. Preserve access to `public` and to both fields through the wider name after its own guard. Check grouping, method visibility, alternatives, nested fields and fresh versus updated analysis. Cover an optional receiver again when [storage projections](Invalidate%20stale%20field%20facts%20after%20record%20writes.md) change.

On the parent, four hidden reads are accepted in the ordinary wide-first cases. Bun and Node print `undefined` while native prints 9. Restricting the read to the declared members also exposes a [native lowering gap](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md) on four legal public reads. Keep those programs executable before changing the analyzer.
