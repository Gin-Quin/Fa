---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, checks, tests]
---

# Record every owned parameter in a whole copy

A retained field contains either a type parameter or a worker pool. Both package analysis paths on `a2895d6a0` accept a task as that parameter in [a spread](../reviews/repros/alpha-workers/ownership/generic-spread.fa), [a pattern binding](../reviews/repros/alpha-workers/ownership/generic-pattern.fa) and [a filter](../reviews/repros/alpha-workers/ownership/generic-filter.fa). Each copies the whole field or element. Require one `MEM003` at each task call. An integer or a shared handle satisfies this parameter requirement. Check [the body itself](Reject%20copies%20of%20unique%20handles%20and%20their%20owners.md) independently when the copied field could still hold a pool.

The pool can determine the ownership category before the traversal has seen every parameter. Collect all owned parameters of the copied parts regardless of sibling order. Stop at ownership boundaries, respect selected members and visit shared and recursive structures only once per query. Test two distinct parameters, repeated parameters, an unresolved sibling and a selection beyond the first 64 members. Preserve the existing category result and the behavior of operations that do not copy items.
