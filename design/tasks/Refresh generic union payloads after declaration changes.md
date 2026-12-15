---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags:
  - generics
  - unions
  - ownership
ids:
- '22'
depends-on:
  - "[[Preserve union declaration versions across edits]]"
  - "[[Distinguish selected generic copies from legacy requirements]]"
  - "[[Reject copies of unique handles and their owners]]"
---

# Refresh generic union payloads after declaration changes

[Complete pending data](Complete%20pending%20union%20payloads%20before%20publishing%20types.md) and [preserve each revision](Preserve%20union%20declaration%20versions%20across%20edits.md) first. Use the matching, complete payload for every selected union member in the ownership graph. The current restriction returns `Unresolved` for all instances of generic unions and for a nominal whose local list hides a published one. Retain the distinction between incomplete data and an actual bare member. Check the [original reader and ownership probes](../reviews/repros/ownership-categories/), error payloads, relations, both engines and imported and local copies after edits and undo. Compare 9,000 declarations to the earlier 115 ms baseline and the rejected 215 ms attempt.

The stale or incomplete payload problem also affects the ownership proof. In [a generic factory returning a union](../reviews/repros/alpha-workers/generic-pool/main.fa), the standalone checker accepts copying a `Choice<WorkerPool<Member>>` on `5fff5e1ba` and `1d5becfb3`. Expect one `MEM003`. On the latter revision [the direct pool copy](Reject%20copies%20of%20unique%20handles%20and%20their%20owners.md) and the same factory returning a worker already produce that error. Returning an integer must still permit copying. Check these twins again after changing the declaration in a reused session. Use the complete, current payloads for all ownership queries.

Both package analysis paths on `e01187949` also allow [a wrapped worker](../reviews/repros/alpha-workers/ownership/generic-worker-union.fa) and [a task in a generic union](../reviews/repros/alpha-workers/ownership/generic-task-union.fa) through a second generic function that copies its argument. Both require `MEM003`. Keep [the empty member](../reviews/repros/alpha-workers/ownership/generic-empty-member.fa) copiable after narrowing. On `d1aaa78e5` all three pass. On `1d5becfb3` the first two still pass and the last gets a false `MEM003`. Use the selected payloads, including through a generic call, when testing a declaration change and undo.

Pass the narrowed value to a generic function that copies its argument. Both package analysis paths on `a2895d6a0` accept the call [after excluding the worker](../reviews/repros/alpha-workers/ownership/generic-mask-call.fa) and [while the worker is still possible](../reviews/repros/alpha-workers/ownership/generic-possible-worker-call.fa). The former prints `true` on Bun, Node and native O0 and O3. Only the latter should get `MEM003`.

A declared return type can give the same apparent copy requirement to a [copy of a task-bearing argument](../reviews/repros/alpha-workers/ownership/generic-copy-argument.fa) and a [copy of a constant](../reviews/repros/alpha-workers/ownership/generic-copy-constant.fa). Both pass today, including after forwarding [the argument](../reviews/repros/alpha-workers/ownership/generic-forward-argument.fa) or [the constant](../reviews/repros/alpha-workers/ownership/generic-forward-constant.fa). Once the payload is available, check only the copies of the argument. Preserve the integer copies when making ownership facts available to callers.
