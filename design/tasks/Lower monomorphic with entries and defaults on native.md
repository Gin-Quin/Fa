---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - native
  - codegen
  - ownership
ids:
- O23
- WP5
depends-on:
  - "[[Publish signatures and lower monomorphic with]]"
  - "[[Handle native resource ownership through projections]]"
---

# Lower monomorphic with entries and defaults on native

**O23 — Monomorphic with native entries/defaults.** Reimplement P partial/default_values against current return destinations, small returns and counted env protocol. ([§3.4, slice 23](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: defining-functions §Partial application with with; foreign-code §Releasing C resources (Q6).

[Ownership snapshots](../archive/README.md#ownership-snapshots)
