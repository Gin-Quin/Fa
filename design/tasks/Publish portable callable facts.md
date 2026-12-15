---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - memory
  - ownership
ids:
- O6
depends-on:
  - "[[Keep the selected generic instance with an exported function]]"
  - "[[Distinguish implicit stores from explicit copies in published requirements]]"
---

# Publish portable callable facts

**O6 — Portable callable facts.** Port P provenance data structures, stable merge/hash/substitution and interface/session publication. ([§3.4, slice 6](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Explicit copy / §Closures; generics §Copy conditions; foreign-code §Releasing C resources (Q9).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

Carry the application of each generic callback through the callable interface. Record which formal and binder are applied to which outer parameters or fixed types. For a parameter `f: <T>(x: T) => Integer`, changing `f([1])` to `f(1)` must change the published application and invalidate affected callers. Retain collection and recursive structure through substitution. Keep the copy requirements of different supplied lambdas separate.

Extend the existing interface facts. Preserve owner and parameter order, merge by semantic identity, and test forwarding, provider disposal, tree eviction, edit and undo against clean analysis. Reordering internal identifiers must not change the result. Check captures when creating the environment. Copying a concrete function handle does not reinstantiate its body.
