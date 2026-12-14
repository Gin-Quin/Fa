---
status: backlog
priority: Non classée
area: References
tags:
  - checks
  - references
---

# Describe assignment effects in signatures

**A signature does not say what it assigns (held-references, 2026-11-26; [every place on the path](../decisions.md#a-held-reference-protects-every-place-on-the-path)).**
`mutates team` is read as "may assign every field of `team`", so `team.members[tick(team)] = 7` is refused when `tick` only counts, unless it declares `mutates team.count`; and a map entry's field held while a callee that takes the map adds keys is refused (`joint/j20-map-field-param.fa`), where the same code in a local function is accepted (`f06`). An effect kind for assignments (or inferred paths kept precise in the signature) would let the in-place changes through. One hole left on purpose, to decide: an element assigned with an index that only may be the held one (`rows[at] = …` while `rows[0]` is held) is not refused, because the same comparison keeps the map whose other keys a later step adds accepted (`design/reviews/repros/held-references/path-assigned-holes.fa`).

[References held across operations](../todo.md#References%20held%20across%20operations)
