---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, checks, tests]
---

# Record generic copy requirements through union projections

A generic function [copies a parameter into a union](../reviews/repros/alpha-workers/ownership/generic-duplicate.fa). Its other possible result is a pool. On `d1aaa78e5` both checkers accept a task, worker or pool as the item. The same happens for [a conditional](../reviews/repros/alpha-workers/ownership/generic-conditional.fa) and [a retained field inside a projection](../reviews/repros/alpha-workers/ownership/generic-nested.fa). Require one `MEM003` at each invalid instantiation. The generic definition and a call with an integer must pass.

Record each type parameter whose data the conversion can actually copy. An unrelated unique alternative can settle the ownership of the entire target without settling which parameters need to be copyable. Keep every possible result, including after a conditional join. Check fields by the selected projection. The [omitted parameter](../reviews/repros/alpha-workers/ownership/generic-omit.fa) contains a pool but contributes no copied data. This program must print `42`.

Cover nested products, a forwarded generic call, shared handles and recursive types. Preserve previously required checks. These examples need neither [a stale named union](Refresh%20generic%20union%20payloads%20after%20declaration%20changes.md) nor [an import cycle](Propagate%20generic%20copy%20checks%20through%20import%20cycles.md).

[Select the same generic record type](../reviews/repros/alpha-workers/ownership/generic-equal-record.fa) inside a union. Its field has a unique alternative alongside the generic parameter. Both pipelines on `d1aaa78e5` accept a task here. Matching source and destination types still need every retained parameter checked. The type of a sibling field or an alternative cannot discharge that obligation.
