---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, optionals, types, records, patterns]
---

# Match optional native payloads against structural record types

[Test a record with extra fields against a smaller shape](../reviews/repros/alpha-projections/structural-test.fa). At `8cf0cddbc` both checker paths pass and Bun and Node print `true` then `false`. Native O0 and O3 fail to lower the type test. This example needs no reference alias.

Respect [structural compatibility](../../documentation/advanced/structural-typing.md#what-is-compared) when testing the alternative. Check presence, absence, a matching record, grouped subjects and the empty record. Keep the existing diagnostic on incompatible tests. Compare exact type tests through [a narrower view](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).
