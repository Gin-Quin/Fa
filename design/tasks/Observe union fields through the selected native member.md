---
status: blocked
priority: P1
milestone: alpha
area: Native
tags: [native, unions, references, records, types]
depends-on: ["[[Reject ambiguous union choices inside record fields]]", "[[Observe borrowed native records through their checked type]]", "[[Read boxed union alternatives through narrower native references]]"]
---

# Observe union fields through the selected native member

[Bind two views of a single source field](../reviews/repros/alpha-projections/selected-views.fa). At `8cf0cddbc` both checker paths pass. Native O0 and O3 show both fields through each view and compare equal in both directions. Bun and Node show only `x = 1` for the first and only `y = 2` for the second. Both comparisons must give false.

Retain the selected member through each binding. Check [two equal projections](../reviews/repros/alpha-projections/selected-equality.fa) with different hidden fields. Require `{ slot = { public = 3 } } true true`. Check [the same field as a record and as a selected alternative](../reviews/repros/alpha-projections/same-fields.fa) in either order. Both should still compare equal. Include grouped, optional, nested and already boxed fields. Preserve owner lifetimes, live writes and member selection without manufacturing an owned value for the read.

[Read a scalar and print the enclosing optional record](../reviews/repros/alpha-projections/union-field-observation.fa). At `8cf0cddbc` both native builds fail on the scalar. [Checking both optional inputs before binding the aliases](../reviews/repros/alpha-projections/union-field-guard.fa) reveals hidden fields and two false comparisons. The stored field is a plain record and its checked type is a union. Require `5 { m = 5, slot = { public = 3 } } true true` in both programs. Check this before enabling [the scalar read](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).
