---
status: backlog
priority: Non classée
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

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
