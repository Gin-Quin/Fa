---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, concurrency, workers, types, checks]
---

# Resolve worker annotations as handles for callers

In [an ordinary parameter](../reviews/repros/alpha-workers/parameter/main.fa), using the name of the [worker](../reviews/repros/alpha-workers/parameter/Burst.worker.fa) as its type gives `E-TYPE-1` on `1a904fba1`. The message says a `Burst` is not accepted where a `Burst` is expected. The same issue occurs in an annotated local or a record field. With [the inferred handle type](../reviews/repros/alpha-workers/parameter/inferred.fa), Bun and native both print 11.

The [caller borrows a worker handle](../../documentation/advanced/concurrency.md#using-workers). Resolve written types accordingly, keeping the state inside the worker and the initial state of a pool distinct. A helper can await a method and the caller can still stop the worker. On a synchronous native call the same helper can block. Retain the blocking diagnostic on JavaScript, the ban on copying handles and the restriction on field access. Test a genuine mismatch with a diagnostic that distinguishes state from handle.

A [written generic type argument](../reviews/repros/alpha-workers/ownership/generic-written-worker.fa) has the same problem on `a2895d6a0`. The standalone checker and both package paths give `E-TYPE-1` on the worker constructor. [Inference](../reviews/repros/alpha-workers/ownership/generic-inferred-worker.fa) succeeds. Both calls should borrow the same handle and complete silently.
