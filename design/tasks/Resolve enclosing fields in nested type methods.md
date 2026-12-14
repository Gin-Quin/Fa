---
status: backlog
priority: Non classée
area: Types
tags:
  - calls
  - ownership
  - types
---

# Resolve enclosing fields in nested type methods

Methods of a nested type must resolve the enclosing owner's fields: `World.Node` cannot currently read `owner.nodes` for a `World` parameter (EFF008/AN001). Reproduction: `design/reviews/repros/links-1a-2/pre-existing-nested-type-outer-field.fa` (also blocks `design/reviews/repros/links-1a-2/nested-default-effects.fa`).

[Findings outside the links reference branch (second review)](../todo.md#Findings%20outside%20the%20links%20reference%20branch%20%28second%20review%29)
