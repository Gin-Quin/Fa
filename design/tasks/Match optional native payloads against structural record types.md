---
status: blocked
priority: P1
milestone: alpha
area: Native
depends-on: ["[[Lower native field reads through narrower structural references]]", "[[Keep explicitly optional native references on the complete slot]]", "[[Retain native record layouts when reseating references]]"]
tags: [native, optionals, types, records, patterns]
---

# Match optional native payloads against structural record types

[Test a record with extra fields against a smaller shape](../reviews/repros/alpha-projections/structural-test.fa). At `8cf0cddbc` both checker paths pass and Bun and Node print `true` then `false`. Native O0 and O3 fail to lower the type test. This example needs no reference alias.

Respect [structural compatibility](../../documentation/advanced/structural-typing.md#what-is-compared) when testing the alternative. Check presence, absence, a matching record, grouped subjects and the empty record. Keep the existing diagnostic on incompatible tests. Compare exact type tests through [a narrower view](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).

A first change also exposed wrong results when testing a reference after [replacement with absence](Keep%20explicitly%20optional%20native%20references%20on%20the%20complete%20slot.md) or [a change of layout](Retain%20native%20record%20layouts%20when%20reseating%20references.md). The former must give the absence branch, and the latter must read the second record's 5.
