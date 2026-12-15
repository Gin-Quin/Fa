---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, references, records, types, optionals]
---

# Retain native record layouts when reseating references

[Move a reference from a wider record to one with the declared layout](../reviews/repros/alpha-projections/reseat-record.fa). Both package checks at `8cf0cddbc` accept it. Bun and Node print `{ public = 5 } { public = 3 } 5`. Native O0 and O3 misread the new record, including its public field. An earlier alias must keep designating the first record.

Preserve the storage layout with the chosen [reference](../../documentation/advanced/reference-checking.md#use-and-mutable-use) across branches, joins, reads and writes. The untaken branch must still read 3 from both names. Check different offsets, several reseats, a captured reference and optional records with a positive type test. Keep `REF006` for incompatible reseating. Compare [whole observations](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md).

[Keep an alias across two possible layouts](../reviews/repros/alpha-projections/reseated-equality.fa). At `8cf0cddbc` both checker paths pass and both native builds fail. Require `true 3` after the reseat and `false 3` on the other branch. The alias held before the change must retain its original designation when whole comparisons become available.
