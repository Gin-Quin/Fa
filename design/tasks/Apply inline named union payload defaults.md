---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - unions
  - ownership
ids:
- O28
depends-on:
  - "[[Remap global Sync payloads]]"
---

# Apply inline named union payload defaults

**O28 — Inline named-union payload defaults.** Port P member_fields/member_defaults, object lookup and both backend binder forwarding, hash tag112. ([§3.4, slice 28](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: unions §Named unions; foreign-code §Releasing C resources (Q6/Q9).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

[Omit a field in an inline payload](../reviews/repros/alpha-defaults/union-inline/). Both package analysis modes refuse `Choice.Full {}` with `E-OBJ-2` at line 8. Require `init` then `Choice.Full { item = 37 }`, as with a named payload. Remove the refusal marker when this passes.
