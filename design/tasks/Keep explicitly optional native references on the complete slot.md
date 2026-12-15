---
status: blocked
priority: P1
milestone: alpha
area: Native
tags: [native, references, optionals, records]
---

# Keep explicitly optional native references on the complete slot

[Bind an optional narrower reference after testing its slot](../reviews/repros/alpha-projections/narrow-slot.fa), then replace the slot with `none`. At `8cf0cddbc` both checks accept the code. Bun and Node print 7. Native O0 and O3 print 0. Using the full record type gives 7 everywhere. Removing the initial guard also preserves the JavaScript result, but both native builds then fail.

An [optional place](../../documentation/advanced/reference-checking.md#use-and-mutable-use) still designates the complete slot. Observe later absence and replacement through both `use` and `mutable use`. Check with and without the first guard, replacement with a different value, captured and module references, optional lookups, and reseatable references with an existing alias. Keep the invalidation of a proven payload reference when its slot is replaced. Preserve checks on incompatible reseating. Compare [projections after testing](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).

A [comparison after clearing the slot](../reviews/repros/alpha-projections/removed-equality.fa) also requires the current absence. Both checks accept it and both native builds fail at `8cf0cddbc`. Require false when comparing the removed value with a present one. Keep this as an activation check for [whole record observations](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md). Include inferred aliases and optional bindings after a guard. A reference selecting just the present payload keeps its existing lifetime restriction.
