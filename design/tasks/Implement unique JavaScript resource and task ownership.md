---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - javascript
  - concurrency
  - ownership
ids:
- O12
depends-on:
  - "[[Count JavaScript function environments]]"
---

# Implement unique JavaScript resource and task ownership

**O12 — Unique Resource/Task ownership on JS.** Reimplement borrowed Resource parameters, owning sinks, replacement/default temporaries and Task consumption using 5/9/10. ([§3.4, slice 12](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Unique values / §Parameters are references / §Lifetimes and destruction; foreign-code §Releasing C resources.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

Check [replacement through a reference to a collection](Destroy%20replaced%20JavaScript%20collections%20through%20references.md) alongside the general owning sinks.
