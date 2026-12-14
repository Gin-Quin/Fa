---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - runtime
  - reactivity
---

# Refine top-level facts across reactive loops

Conservative rejection (lower priority) — a top-level fact (or a reference) about a module-level value a `watch` block or a function names, across a loop of the top level, in a file with a `watch` block (any task of any file may flush there: `other_code_names` counts the blocks as starts; `design/reviews/repros/reactive-wait-flush/review-1/loop-facts-top-level.fa`, review 5b of reactive-wait-flush).

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)
