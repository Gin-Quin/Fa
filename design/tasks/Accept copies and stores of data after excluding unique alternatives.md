---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, unions, checks, generics, tests]
depends-on: ["[[Reject copies of unique handles and their owners]]"]
---

# Accept copies and stores of data after excluding unique alternatives

On `d1aaa78e5`, a stored `Choice.Idle` containing only an integer gets `MEM002` both [with](../reviews/repros/alpha-workers/ownership/narrowed-store.fa) and [without](../reviews/repros/alpha-workers/ownership/worker-implicit.fa) an explicit copy. A different tag owns a worker. [Reading a copied member](../reviews/repros/alpha-workers/ownership/task-read.fa) when a different tag contains a task gets `MEM003`. Expect `42` for all three.

An [integer copied into a wider union](../reviews/repros/alpha-workers/ownership/widen-task.fa) also gets `MEM003` and a secondary `MEM002`. Expect `true`. A [generic function copying a constant](../reviews/repros/alpha-workers/ownership/unused-copy-parameter.fa) gets a spurious copy requirement on its unused parameter. It should accept a worker and complete silently.

Use the actual transferred data in both the copy and store checks. Require the previous refusals for a retained owner, a copy before narrowing and reuse after a real move. Keep destruction and task cancellation correct on all engines. These examples pin pre-existing diagnostics until those positive and negative checks pass. Remove only the markers for the verified admissions.

A [projection keeping only an integer](../reviews/repros/alpha-workers/ownership/generic-discard-plain.fa) also requires a copy of the discarded task on `a2895d6a0`. Expect silent completion, as for [the same discarded field with an additional alternative](../reviews/repros/alpha-workers/ownership/generic-discard-field.fa).
