---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, checks, tests]
depends-on: ["[[Record generic copy requirements through union projections]]"]
---

# Check implicit generic copies through union projections

The standalone checker and both package analysis paths on `a2895d6a0` accept a task in [a copied binding](../reviews/repros/alpha-workers/ownership/generic-stored.fa) and [a conditional argument](../reviews/repros/alpha-workers/ownership/generic-argument.fa) when an alternative holds a pool. Removing the pool restores a single `MEM003` at each call. The same difference occurs for [an inferred worker](../reviews/repros/alpha-workers/ownership/generic-worker-argument.fa). Require the copy condition for data actually copied, even when another option already determined the category.

After move analysis, distinguish an actual copy of a place from [passing it directly](../reviews/repros/alpha-workers/ownership/generic-direct.fa), [choosing fresh results](../reviews/repros/alpha-workers/ownership/generic-fresh-argument.fa) and [discarding the only generic field](../reviews/repros/alpha-workers/ownership/generic-discard-field.fa). Keep all three controls valid. Cover shared handles, proven transfers and branches with one copied result. Preserve the existing diagnostic on the [plain discarded field](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md) until its separate correction. This concerns the source of the requirement before [publication](Distinguish%20implicit%20stores%20from%20explicit%20copies%20in%20published%20requirements.md).

[Project a returned pair into a map](../reviews/repros/alpha-projections/implicit-token.foreign.fa). The row has its own destructor, so the projection must copy the retained field. Both package analysis paths accept a token with a destructor at `699e69655`. Native O0 and O3 print `drop 42` twice around the size 1 for the one token. Reject the instantiation with `MEM003`. With an explicit copy and no other destination alternative, this refusal already occurs. Keep [the integer projection](Run%20generic%20resource%20finalizers%20once%20per%20instance.md) valid.

Repeat the [map projection with an additional result alternative](../reviews/repros/alpha-projections/generic-map-destroy.foreign.fa) after removing `copy`. Both implicit forms destroy the token twice on native and each requires one `MEM003`, even though the explicit forms currently differ.

[Keep only the number from a generic record returned by reference](../reviews/repros/alpha-projections/snapshot-omitted.foreign.fa). The omitted token belongs to the source. At `8cf0cddbc` both checks pass, and Bun, Node, web and native print 42 and one destruction. Keep that behavior through grouping. Preserve the existing refusals on the [bound and indexed projections](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md) until their separate correction. [Add a real copy of the omitted field](../reviews/repros/alpha-projections/snapshot-witness.foreign.fa) and require `MEM003` citing the explicit copy, never the earlier narrowing store. The [retained field](../reviews/repros/alpha-projections/snapshot-call.foreign.fa) requires its own refusal. Check both kinds of store across imported and forwarded functions.
