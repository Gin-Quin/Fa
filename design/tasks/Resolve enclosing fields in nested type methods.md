---
status: backlog
priority: Non classée
milestone: beta
area: Types
tags:
  - calls
  - ownership
  - types
---

# Resolve enclosing fields in nested type methods

Methods of a nested type must resolve the enclosing owner's fields: `World.Node` cannot currently read `owner.nodes` for a `World` parameter (EFF008/AN001). Reproduction: `design/reviews/repros/links-1a-2/pre-existing-nested-type-outer-field.fa` (also blocks `design/reviews/repros/links-1a-2/nested-default-effects.fa`).
