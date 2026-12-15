---
status: blocked
depends-on: ["[[Keep explicitly optional native references on the complete slot]]", "[[Retain native record layouts when reseating references]]"]
priority: P1
milestone: alpha
area: Native
tags: [native, references, records, types, optionals]
---

# Observe borrowed native records through their checked type

[Compare two borrowed records](../reviews/repros/alpha-projections/observe-aliased.fa) with the same visible field and different hidden fields. At `8cf0cddbc` both checker paths pass. Bun and Node print `{ public = 3 } true 3`, then 7 twice. Native O0 and O3 also show `before` and `tail` and report false. [Observing the optional before a guard](../reviews/repros/alpha-projections/observe-optional.fa) also shows the hidden fields when present. Absence must print `none`.

Follow the original place for field and method access. Observe only the [checked view](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) when printing, interpolating and comparing values. Check direct and grouped members, aliases of aliases, nested and optional records, two different underlying layouts, a literal on each side and unequal visible fields. Preserve owner lifetimes, move and copy choices, reference results and legal writes. A borrowed view must not acquire ownership.

[Compare the full record with a narrower reference to it](../reviews/repros/alpha-projections/different-views.fa). At `8cf0cddbc` Bun and Node give false twice. Native O0 and O3 give true twice. Preserve the visible field set and the current layout of each operand, including a literal, a previously reseated reference or a cleared slot. Cover both operand orders. Verify the [stored union alternative](Read%20boxed%20union%20alternatives%20through%20narrower%20native%20references.md) before releasing newly executable comparisons.
