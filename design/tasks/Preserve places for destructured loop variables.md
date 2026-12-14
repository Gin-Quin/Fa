---
status: backlog
priority: Non classée
area: Iteration
tags:
  - ownership
  - patterns
  - collections
  - iteration
---

# Preserve places for destructured loop variables

Destructured loop variables must keep their element places: `for { value } in values { value += 10 }` currently assigns to a JavaScript `const`, the evaluator keeps 1, and native/wasm correctly produce 11. Reproduction: `design/reviews/repros/links-1a-2/pre-existing-destructured-loop-write.fa`; the loops specification requires references; on JavaScript a destructured name is also a copy when the body replaces its element or writes its field by index (`design/reviews/repros/js-loop-variable-reference/destructured.fa`: Bun `pair 1 2`, native `pair 11 12`; `destructured-field.fa`: Bun `field 1 2`, native `field 11 2`): bind the names to `items[position]` fields when the loop is `REPLACES_ELEMENTS` or written (review of js-loop-variable-reference, 2026-12-11).

[Findings outside the links reference branch (second review)](../todo.md#Findings%20outside%20the%20links%20reference%20branch%20%28second%20review%29)
