---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - references
  - ownership
ids:
- O26
depends-on:
  - "[[Implement concrete function coercions]]"
---

# Resolve hoisted and qualified function aliases

**O26 — Hoisted and qualified function aliases.**
Port P static_function_aliases/computed-functions/init-order and FN110 changes; retain mono generic-to-concrete aliases. ([§3.4, slice 26](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: defining-functions §Function expressions / §Methods; foreign-code §Releasing C resources. Include a compile-time function declaration whose RHS is `copy original`; regular `let alias = copy original` already uses O4, while the current static-declaration checker reports AN001 for that RHS.

[Ownership snapshots](../archive/README.md#ownership-snapshots)
