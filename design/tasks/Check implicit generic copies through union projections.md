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
