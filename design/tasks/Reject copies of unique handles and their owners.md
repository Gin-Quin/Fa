---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on:
  - "[[Check generic copies of retained spread fields and items]]"
  - "[[Check generic copies in destructuring patterns]]"
tags: [ownership, checks, workers, concurrency, reactivity, tests]
---

# Reject copies of unique handles and their owners

The standalone checker on `5fff5e1ba` allows explicit copies of a [pool](../reviews/repros/alpha-workers/ownership/copy-pool.fa), a [worker](../reviews/repros/alpha-workers/ownership/copy-worker.fa), a [guard](../reviews/repros/alpha-workers/ownership/copy-guard.fa) and a [subscription](../reviews/repros/alpha-workers/ownership/copy-watch.fa). After shutting down the original pool, submitting to its copy hangs on native and raises a host error on Bun and Node. Writing through the copied guard changes the original on all four runs.

Check the [language category](../../documentation/advanced/memory-management.md#unique-values) of the value being copied. A unique handle and a value owning one require `MEM003` at the copy. A record or array of pools or guards currently passes. A record or array of workers gives only `MEM002`. Keep generic conditions and check projections by the type actually copied. Preserve legal copies of ordinary fields, atoms, mutexes and channels. Keep [secondary errors](Avoid%20cascading%20errors%20when%20copying%20task%20unions.md) separate.

Use the type of the data actually copied. Check a [plain integer stored in a wider union](../reviews/repros/alpha-workers/ownership/copy-into-union.fa), a [narrowed member](../reviews/repros/alpha-workers/ownership/copy-narrowed.fa) and a [remaining subset](../reviews/repros/alpha-workers/ownership/copy-subset.fa). The first two print `42`, the last prints `true`. All three pass a standalone check on `d1aaa78e5`. The initial correction at `1d5becfb3` rejects all three with `MEM003`. Distinguish the selected data from a unique alternative that was excluded or exists only in the destination. A projection that keeps a unique handle must still fail.

Check two more positive cases. After [excluding the only worker member](../reviews/repros/alpha-workers/ownership/generic-mask.fa), both remaining members are empty. In [a record with an unrelated generic field](../reviews/repros/alpha-workers/ownership/generic-unrelated-field.fa), the other field is already known to be idle. Both print `true` on Bun, Node and native O0 and O3 with `a2895d6a0`. Both package analysis paths at `1d5becfb3` incorrectly add `MEM003`. Keep the selected members even when ownership of another part is unresolved. A [remaining worker possibility](../reviews/repros/alpha-workers/ownership/generic-possible-worker.fa) still needs a refusal.

Check the [collection copies](Check%20generic%20item%20copies%20in%20collection%20operations.md), [spreads](Check%20generic%20copies%20of%20retained%20spread%20fields%20and%20items.md) and [patterns](Check%20generic%20copies%20in%20destructuring%20patterns.md) at the definition as well as at instantiation. An opaque field of type `Item | WorkerPool<Member>` can hold a pool even when `Item` is an integer. In contrast, a conversion of just the integer into that wider destination copies no pool. Require proof from the selected data. Keep current refusals while [generic union payloads](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) remain unavailable.

Each retained generic parameter needs a copy check even if a pool independently makes the definition invalid. For a task, expect one call-site `MEM003` per invalid call. In the linked standalone examples the spans are `7:1–25` for the filter, `7:1–22` for the spread, `7:1–20` for the pattern and `7:13–32` for the owned conversion. Compare counts and spans on both package analysis paths with the wrapper's line and indentation accounted for. Integers and shared handles must add no parameter errors. Run those controls with the pool excluded and preserve operations that do not copy items.

Preserve the legal concrete copies in both checks. [Respect proved named alternatives in ownership checks](Respect%20proved%20named%20alternatives%20in%20ownership%20checks.md) and [Check the value copied before widening](Check%20the%20value%20copied%20before%20widening.md).
