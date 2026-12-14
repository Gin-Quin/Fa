---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - references
  - checks
  - diagnostics
---

# Correct REF023 advice for name aliases

**The fix a `REF023` message suggests for a name alias is refused again.**
`use head = names[0]; use again = head`, then `again` read in a function or a `watch` block: the message says "get it inside …: `use again = head`", which reads `head` and is refused again; it should name the aliased reference's value (`names[0]`), in `report_module_reference` (`module_reference_value_text`). Programs: `design/reviews/repros/reactive-refusals/review-1/q3-alias.fa`, `design/reviews/repros/reactive-refusals/review-1/alias-message-module.fa`.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
