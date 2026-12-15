---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, calls, tasks, workers, checks]
---

# Require ownership to stop a borrowed handle

[A helper taking a pool](../reviews/repros/alpha-workers/ownership/attempt-stop.fa) can shut it down while a task in the caller still borrows it. The standalone checker accepts this on `5fff5e1ba`.

A [borrowed parameter](../../documentation/advanced/memory-management.md#unique-values) does not own the value. Report `MEM002` at the operation ending its lifetime through the borrow. Check aliases, captures and qualified paths, keeping diagnosis at the consuming operation. Verify local owner calls and ordinary non-consuming methods with the same spelling. Reconcile module-owned handles and documented close operations with their own lifetime rules.

[Calling shutdown through a guard](../reviews/repros/alpha-workers/retire/Closer.worker.fa) also ends a borrowed pool. The standalone checker accepts this on `5fff5e1ba`. Expect `MEM002` there and keep [the owning removal](../reviews/repros/alpha-workers/retire-owned/Closer.worker.fa) valid. The guard owns its acquisition. It gives access to the protected value without transferring its ownership.
