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
---

# Refresh generic union payloads after declaration changes

**Payloads of generic union instances are built once.**
`nominal_instance` builds an instance's payload list once and keeps it: from `UNSET` payloads when the generic declaration has no data yet (a list that looks final), and from the data of an earlier revision when a reused session (`Session::set_source`, the language server) defines the declaration again under the same instance identity. A view that sets a placeholder list for a global nominal before its global list is published keeps it in front of the published one (`set_payloads` returns early). Readers affected: `payload`/`has_payloads`/`note_payloads` and so the relation and `assign_cache` (a cached answer from a placeholder), the checker's diagnostics in reused sessions (`E-TYPE-1` missed), the merger (publishes the stale list) and both engines (`UNSET` selects the bare-member representation: `codegen-llvm/src/lower/objects.rs`, `codegen-js/src/generate/objects.rs`). A fix needs a pending state distinct from a complete list, never caching relations that read a pending list, and a revision of the declaration carried by its instances, without erasing lists that retained analyses and published interfaces still use, and without a scan of the payload table per declaration (M5's attempt took 9,000 generic unions from 115 to 215 ms). Repros: `design/reviews/repros/ownership-categories/` (the reviewer's four probes that must keep passing, the failing diagnostic probe, M5's three cases). Until then `TypeStore::ownership` answers `Unresolved` for an instance of a generic union and for a nominal whose local list hides a published one.

The stale or incomplete payload problem also affects the ownership proof. In [a generic factory returning a union](../reviews/repros/alpha-workers/generic-pool/main.fa), both checkers accept copying a `Choice<WorkerPool<Member>>` on `5fff5e1ba` and `1d5becfb3`. Expect one `MEM003`. On the latter revision [the direct pool copy](Reject%20copies%20of%20unique%20handles%20and%20their%20owners.md) and the same factory returning a worker already produce that error. Returning an integer must still permit copying. Check these twins again after changing the declaration in a reused session. Use the complete, current payloads for all ownership queries.

Both analysis modes also allow [a wrapped worker](../reviews/repros/alpha-workers/ownership/generic-worker-union.fa) and [a task in a generic union](../reviews/repros/alpha-workers/ownership/generic-task-union.fa) through a second generic function that copies its argument. Both require `MEM003`. Keep [the empty member](../reviews/repros/alpha-workers/ownership/generic-empty-member.fa) copiable after narrowing. On `d1aaa78e5` all three pass. On `1d5becfb3` the first two still pass and the last gets a false `MEM003`. Use the selected payloads, including through a generic call, when testing a declaration change and undo.

Pass the narrowed value to a generic function that copies its argument. Both modes on `a2895d6a0` accept the call [after excluding the worker](../reviews/repros/alpha-workers/ownership/generic-mask-call.fa) and [while the worker is still possible](../reviews/repros/alpha-workers/ownership/generic-possible-worker-call.fa). The former prints `true` on Bun, Node and native O0 and O3. Only the latter should get `MEM003`.

A declared return type can give the same apparent copy requirement to a [copy of a task-bearing argument](../reviews/repros/alpha-workers/ownership/generic-copy-argument.fa) and a [copy of a constant](../reviews/repros/alpha-workers/ownership/generic-copy-constant.fa). Both pass today, including after forwarding [the argument](../reviews/repros/alpha-workers/ownership/generic-forward-argument.fa) or [the constant](../reviews/repros/alpha-workers/ownership/generic-forward-constant.fa). Once the payload is available, check only the copies of the argument. Preserve the integer copies when making ownership facts available to callers.
