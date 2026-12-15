---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Type errors from binding a started call]]"]
tags: [tasks, errors, checks, calls, parameters]
---

# Check pattern binding errors through function values

[A function parameter can hide a destructured field fallback](../reviews/repros/alpha-collection/start-pattern-indirect.fa). Calling the declaration directly, through a typed local or through a parameter all pass with only the task error handled. Account for the selected fallback even when the argument itself was supplied. Preserve the difference between binding and executing the body.

Use the [binding effects of known declarations](Type%20errors%20from%20binding%20a%20started%20call.md) when every possible implementation is known. A typed local initialized directly from a declaration is one case. A function with the same type that can only throw in the body must keep the redundant creation-handler warning. No positional omission is implied by a function value.

When the implementation is unknown, check the [function contract](../../documentation/functions/defining-functions.md). If a parameter pattern can use a field fallback, creation can raise errors permitted by the instantiated signature. Keep the join contract intact. Cover an unknown parameter, a storage read, a conditional with an unknown branch, nested patterns and a change behind a forwarded value. Keep plain scalar calls and inputs with no applicable field default free of extra creation errors.
