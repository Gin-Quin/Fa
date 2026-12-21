---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-6, reactivity, components]
ids: []
depends-on: ["[[Implement language level 5]]"]
---

# Implement language level 6

Implement [reactivity](../../documentation/advanced/reactivity.md) and [components](../../documentation/advanced/components.md).

## When the level opens

Revisit the [component design](../components.md) against the rebuilt pipeline. Check updates during a component’s lifetime and cleanup when it is removed.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
