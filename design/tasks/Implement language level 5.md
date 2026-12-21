---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-5, tasks, cancellation]
ids: []
depends-on: ["[[Implement language level 4]]"]
---

# Implement language level 5

Implement [tasks and cancellation](../../documentation/advanced/concurrency.md) on the active engines.

## When the level opens

Check completion, failure and cancellation of a suspended task. Confirm that each exit cleans up the resources it owns.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
