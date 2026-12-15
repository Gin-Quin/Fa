---
status: todo
priority: P2
milestone: alpha
area: Collections
tags: [collections, native, unions]
---

# Convert concrete keys for native set membership

Test a [range alongside a record](../reviews/repros/alpha-transport/range-membership.fa) and [an integer alongside a string](../reviews/repros/alpha-transport/integer-membership.fa). At `0d4542476` both package analysis paths accept equivalent programs. Bun and Node print `2 true`. Native O0 and O3 refuse to store the tested value in a union at `is in`.

Use the checked conversion of the actual operand when looking up a union key. A variable already typed as the union works. The equivalent literal, local and grouped local must give the same answer for `Set` and `GrowingSet`. Check strings, records, ranges, integers, missing keys and effects in both operands. Preserve the distinction between keys with the same fields.
