---
status: backlog
priority: Non classée
area: Effects
tags:
  - checks
  - calls
  - effects
  - recursion
---

# Distinguish recursive calls from function value uses in EFF021

**`EFF021` takes a function only named for a recursive call, with a wrong `EFF011` beside it.**
The recursion groups of `module_values_used` are the graph of names: `passes` holding `let _again = holder` (never calling it) is "recursive" for `EFF021`, and since the deferred call applies no effect, `holder`'s declared `mutates shared` gets `EFF011` (whose advice is wrong: once the function type declares the effects, `mutates shared` is needed). The base gave the exact `REF001`. Programs: `design/reviews/repros/module-values-final/review-1/permute.py` (scenario `named-only`), `design/reviews/repros/variadic-module-effects/review-1/in-progress-named.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)
