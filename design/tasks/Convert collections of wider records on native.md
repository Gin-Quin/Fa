---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - collections
  - types
  - unions
---

# Convert collections of wider records on native

**Natively, a collection of wider objects is not converted to the collection of the narrower ones.**
`Array<Wide>` returned as `Array<Point>` (also as `Array<Point> | String`), `Map<String, Wide>` as `Map<String, Point>`, `Pool<Wide>` as `Pool<Point>`: `fa check` accepts them, Bun prints the narrower items, native, wasm and native-freestanding refuse "converting a value from Array(…) to Array(…)" (`convert` has no item conversion). Fixture: `packages/cli/tests/programs/union-member-narrower-collection.fa` (in the three LLVM skip lists).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
