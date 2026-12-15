---
status: blocked
priority: P1
milestone: alpha
area: Reactivity
tags:
  - ownership
  - references
  - javascript
  - reactivity
---

# Align copy semantics for mutating parameter aliases

**A default or a `let` naming a `mutates` parameter is shared on JavaScript, copied natively.**
`twice = (first: Array<String>, second: Array<String> = first): Integer mutates first` clears `first`, then returns `second.length`: Bun `0`, native `2` (`design/reviews/repros/js-argument-copies/parameter-default.fa`); the same with `let second = first` (`design/reviews/repros/js-argument-copies/parameter-let.fa`). `transfer` (`lower/copies.rs`) asks `is_mutable_root`, and `is_mutable_place` doesn't count a parameter declared `mutates` (`is_mutated_param` exists beside it): JavaScript shares. The fix changes every engine's copy decisions: its own task.

[A mutating receiver](../reviews/repros/alpha-transport/receiver-range.fa) saves a field with `let old = self.value` before assigning another range. On `0d4542476` Bun and Node print the new range `3..=4` through the old binding. Native O0 and O3 print the original `1..2`. This example has no union or worker. Preserve a value bound before the write, including through a field or an ordinary parameter. Keep mutations visible through real references.

[Store a plain record read from an alias](../reviews/repros/alpha-projections/alias-snapshot.fa), then change a field through the owner. At `8cf0cddbc` both checks pass. Bun and Node print `5 5`, native O0 and O3 print `5 3`. Both names have the same type. Reading directly from the owner or spelling out the copy restores `5 3` everywhere.

Keep the [stored value](../../documentation/advanced/structural-typing.md#copying-narrows-referencing-does-not) independent while the [reference](Keep%20narrower%20JavaScript%20references%20attached%20to%20their%20owner.md) continues to reflect the owner. Check direct and grouped aliases, plain and optional receivers, same and narrower views, inferred and annotated copies and writes in both directions. Preserve the rules for collection and unique fields.

[Return a field selected from either a local record or a parameter](../reviews/repros/alpha-projections/mixed-return.fa). Both checks accept this at `8cf0cddbc`. Mutating both returned records gives `9 9 9` on Bun, Node and both web builds. Reversing the writes gives `8 8 8`. Native O0 and O3 give the required `3 8 9` in both orders. An explicit copy works. Check each arm separately and together. Preserve genuine reference results, moves and sharing when every possible source remains stable.

[Save a value from a pattern](../reviews/repros/alpha-projections/arm-snapshot.fa). At `334baa0ee` Bun, Node and web give `7 7` then `7` whether the second read uses the live name or its owner. Both must give `5 7` then `7`. Also check a direct field and an explicit copy. Track the stale [native pattern binding](Destructure%20record%20payloads%20in%20native%20optional%20patterns.md) separately.

[Save an element named by a dependent parameter](../reviews/repros/alpha-projections/snapshot-dependent.fa) before a write covered by the owner. Reverse the direction by [saving the indexed element](../reviews/repros/alpha-projections/snapshot-owner-index.fa) and declaring the write on the dependent parameter. Both checks accept these at `8cf0cddbc`. Bun, Node and web give `5 3 5`, native O0 and O3 give the required `3 3 5`. Keep the same result with a lookup, a grouped read or a declaration covering the whole array. Retain the distinct [write permission checks](Check%20dependent%20writes%20covered%20by%20the%20owner.md).

[Name an iterator before finding an element or collecting its values](../reviews/repros/alpha-projections/snapshot-iterator.fa). At `8cf0cddbc` all six JavaScript builds give `5 5 5 5`. Both native levels give the required `3 3 3 5`. Test with and without naming the iterator, keeping a live reference distinct from an ordinary stored result. [Awaited reference signatures](Reject%20reference%20results%20in%20async%20function%20types.md) require a separate refusal.

[Save a required value before mutating it](../reviews/repros/alpha-projections/snapshot-requirement.fa). At `8cf0cddbc` Bun, Node and web give `5 3 5`, native O0 and O3 give the required `3 3 5`. Preserve the explicit copy and the live write.

[Store a projected field returned by a borrowed call](../reviews/repros/alpha-projections/snapshot-call.fa). JavaScript gives `5 5` and native gives the required `3 5`. [The generic version with a unique field](../reviews/repros/alpha-projections/snapshot-call.foreign.fa) is also accepted and runs the destructor twice on JavaScript. Require `MEM003` and keep an explicit reference valid with one destruction.

The candidate repeats a parameter search for each store. Check equal numbers of parameters and stores reading the first or the last parameter. Require linear additional work when doubling both. Recheck all mutation sources before enabling the change.

[Store an element before an invalidating write](../reviews/repros/alpha-projections/snapshot-invalidate.fa) and expect `3 5`. [Save an argument before a borrowed callback writes it](../reviews/repros/alpha-projections/snapshot-callback.fa) and expect `3 3 5` then 5. Check both declared and inferred callback effects, including a write by the lambda to its own parameter. [Use an optional receiver](../reviews/repros/alpha-projections/snapshot-optional-views.fa) and require `3 3 3 3 5` for lookup, search, filtering, reversal and the changed original.

Before relying on sharing for a binding, establish stability through every possible source, including the owner of the elements. Check that proof before [attaching JavaScript references](Keep%20narrower%20JavaScript%20references%20attached%20to%20their%20owner.md). Before recognizing more stores of projected values, check the [retained generic data and diagnostic location](Check%20implicit%20generic%20copies%20through%20union%20projections.md). Keep this action open through both checks.
