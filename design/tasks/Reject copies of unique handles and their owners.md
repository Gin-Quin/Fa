---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, workers, concurrency, reactivity, tests]
---

# Reject copies of unique handles and their owners

Both check pipelines on `5fff5e1ba` allow explicit copies of a [pool](../reviews/repros/alpha-workers/ownership/copy-pool.fa), a [worker](../reviews/repros/alpha-workers/ownership/copy-worker.fa), a [guard](../reviews/repros/alpha-workers/ownership/copy-guard.fa) and a [subscription](../reviews/repros/alpha-workers/ownership/copy-watch.fa). After shutting down the original pool, submitting to its copy hangs on native and raises a host error on Bun and Node. Writing through the copied guard changes the original on all four runs.

Check the [language category](../../documentation/advanced/memory-management.md#unique-values) of the value being copied. A unique handle and a value owning one require `MEM003` at the copy. A record or array of pools or guards currently passes. A record or array of workers gives only `MEM002`. Keep generic conditions and check projections by the type actually copied. Preserve legal copies of ordinary fields, atoms, mutexes and channels. Keep [secondary errors](Avoid%20cascading%20errors%20when%20copying%20task%20unions.md) separate.
