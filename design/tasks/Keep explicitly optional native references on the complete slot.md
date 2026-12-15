---
status: blocked
depends-on: ["[[Check local assignments against physical storage]]"]
priority: P1
milestone: alpha
area: Native
tags: [native, references, optionals, records]
---

# Keep explicitly optional native references on the complete slot

[Bind an optional narrower reference after testing its slot](../reviews/repros/alpha-projections/narrow-slot.fa), then replace the slot with `none`. At `8cf0cddbc` both checks accept the code. Bun and Node print 7. Native O0 and O3 print 0. Using the full record type gives 7 everywhere. Removing the initial guard also preserves the JavaScript result, but both native builds then fail.

An [optional place](../../documentation/advanced/reference-checking.md#use-and-mutable-use) still designates the complete slot. Observe later absence and replacement through both `use` and `mutable use`. Check with and without the first guard, replacement with a different value, captured and module references, optional lookups, and reseatable references with an existing alias. Keep the invalidation of a proven payload reference when its slot is replaced. Preserve checks on incompatible reseating. Compare [projections after testing](Lower%20native%20field%20reads%20through%20narrower%20structural%20references.md).

A [comparison after clearing the slot](../reviews/repros/alpha-projections/removed-equality.fa) also requires the current absence. Both checks accept it and both native builds fail at `8cf0cddbc`. Require false when comparing the removed value with a present one. Keep this as an activation check for [whole record observations](Observe%20borrowed%20native%20records%20through%20their%20checked%20type.md). Include inferred aliases and optional bindings after a guard. A reference selecting just the present payload keeps its existing lifetime restriction.

[Look up an optional element and bind a second reference](../reviews/repros/alpha-projections/lookup-optional-slot.fa). At `8cf0cddbc` Bun and Node give `3 7`. Both native levels fail to build. With required elements, Bun, Node, both web builds and both native builds give `3 7`. Preserve the difference between a missing element and an optional stored element.

Check [inferred views](Preserve%20optional%20fields%20when%20inferring%20a%20narrower%20reference.md) and [assignment compatibility](Check%20local%20assignments%20against%20physical%20storage.md) before enabling accesses. Exercise removal, replacement and a field write through captured and module aliases. Require 7, 5 and 14 respectively. Verify the complete program through [nested union observations](Observe%20union%20fields%20through%20the%20selected%20native%20member.md), including exact layouts and reseating.

Exercise the explicitly optional bindings first. Repeat every [inferred binding](Preserve%20optional%20fields%20when%20inferring%20a%20narrower%20reference.md) on the combined change before landing. Require the current declaration and representation at the final slot even when the value is known present at binding.
