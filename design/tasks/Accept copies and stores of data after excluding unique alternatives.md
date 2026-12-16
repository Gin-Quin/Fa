---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, unions, checks, generics, tests]
depends-on: ["[[Reject copies of unique handles and their owners]]"]
---

# Accept copies and stores of data after excluding unique alternatives

Two independent checks cover concrete data. [Respect proved named alternatives in ownership checks](Respect%20proved%20named%20alternatives%20in%20ownership%20checks.md) and [Check the value copied before widening](Check%20the%20value%20copied%20before%20widening.md).

A [generic function copying a constant](../reviews/repros/alpha-workers/ownership/unused-copy-parameter.fa) gets a spurious copy requirement on its unused parameter. It should accept a worker and complete silently.

Use the actual transferred data in both the copy and store checks. Require the previous refusals for a retained owner, a copy before narrowing and reuse after a real move. Keep destruction and task cancellation correct on all engines. These examples pin pre-existing diagnostics until those positive and negative checks pass. Remove only the markers for the verified admissions.

A [projection keeping only an integer](../reviews/repros/alpha-workers/ownership/generic-discard-plain.fa) also requires a copy of the discarded task on `a2895d6a0`. Expect silent completion, as for [the same discarded field with an additional alternative](../reviews/repros/alpha-workers/ownership/generic-discard-field.fa).

[Project a returned reference into a record without the token](../reviews/repros/alpha-projections/snapshot-omitted.foreign.fa). The direct and grouped calls pass on `8cf0cddbc`. Bind the returned box first with `use old = try first(items)` and store `old.value`, or bind its field with `use old = (try first(items)).value` and store `old`. Alternatively, assert a nonempty array and store `items[0].value` directly. Both analysis paths report `MEM003` on all three versions. Require 42 then one `destroy 3` for each. Adding the [explicit copy](../reviews/repros/alpha-projections/snapshot-witness.foreign.fa) must keep the refusal and attribute it to that copy. The [implicit copy check](Check%20implicit%20generic%20copies%20through%20union%20projections.md) must preserve these existing refusals until the omitted field is handled here.
