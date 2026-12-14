---
status: backlog
priority: Non classée
area: References
tags:
  - collections
  - checks
  - ownership
  - references
---

# Allow find through named map chains

**`find` through a local naming a `map` chain is refused (`MEM002`, a sound false refusal; pre-existing, found by native-find-map-drop, 2026-12-09).**
`let made = rows.values().map((number) => Resource { value = number })` then `let found = made.find(…)`: "can't be moved out of `rows`", though the found value is one `map` made (written as one chain, it is accepted, and `made.toArray()` is too): `places_of` gives the call through the local the places of the iterator's source. Exempt the values `made_by_map` finds before `taken_root` reports the take. Program: `design/reviews/repros/native-find-map-drop/engineer/find-through-local.foreign.fa` (expected `drop 1`, `found 2`, `drop 11`, `direct 12`, `drop 12`, `drop 2`).

[References held across operations](../todo.md#References%20held%20across%20operations)
