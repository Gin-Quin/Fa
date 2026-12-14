---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - collections
  - calls
  - reactivity
---

# Track native derived reads inside map callbacks

**Natively, a `derived` value over `map` whose callback reads a relation side never runs again when the side changes.**
`town.people.map((person) => "{person.bestFriendOf.size}")` stays at its first value natively; Bun follows it, and `find` with the same callback follows it on both (`design/reviews/repros/relation-side-source-in-object/map-callback.fa`; the same gap through `map` for one-to-one, symmetric and owner sides). The fix is in how `map`'s callback parameter is given a source (analyzer or `reactivity.rs`), not in the relation runtime.

[3. Completeness](../todo.md#3.%20Completeness)
