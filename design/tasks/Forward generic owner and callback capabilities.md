---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - generics
  - calls
  - ownership
ids:
- O20
depends-on:
  - "[[Unify Bun pointer capabilities]]"
---

# Forward generic owner and callback capabilities

**O20 — Generic owner/callback capability forwarding.** Close G full-suite failures with current metadata/origins; static generic callbacks only per 1. ([§3.4, slice 20](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: generics §Copy conditions; foreign-code §Releasing C resources; defining-functions §Function types.

[Ownership snapshots](../archive/README.md#ownership-snapshots)
