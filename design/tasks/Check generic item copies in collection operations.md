---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, collections, checks, tests]
depends-on: ["[[Record generic copy requirements through union projections]]"]
---

# Check generic item copies in collection operations

On `a2895d6a0`, [filtering opaque items](../reviews/repros/alpha-workers/ownership/generic-filter.fa) and [converting a source containing a task](../reviews/repros/alpha-workers/ownership/generic-from-owned.fa) both miss `MEM003` at instantiation. The copied field can be an item or a pool. Require the copy condition for the retained parameter. Check [the body itself](Reject%20copies%20of%20unique%20handles%20and%20their%20owners.md) independently when the pool is possible.

A [widening conversion](../reviews/repros/alpha-workers/ownership/generic-from.fa) and [its contextual form](../reviews/repros/alpha-workers/ownership/generic-from-context.fa) copy only integers. Both print `1` on Bun and Node. [A filter of an integer literal](../reviews/repros/alpha-workers/ownership/generic-filter-literal.fa) also prints `1` on native O0 and O3. Collecting all parameters of the output adds a wrong call error in each case on `ed79f5d89`. Track [native constructor conversion](Convert%20items%20passed%20to%20native%20collection%20constructors.md) separately.

Use the same selection as explicit copies, starting with the actual item producer. Check both receivers and source arguments, iterators, transformed values, retained keys, ignored results, nested projections, shared handles and both orders of distinct parameters. Preserve existing refusals and the exception for fresh iterator results.
