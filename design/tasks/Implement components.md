---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-6, components]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Implement components

Implement [components](../../documentation/advanced/components.md) on the [reactivity of level 6](Implement%20language%20level%206.md). Today, the parser refuses `component`.

## When the work opens

- Revisit the [component design](../components.md) against the rebuilt pipeline. It was written for the previous compiler.
- Check updates during the lifetime of a component, and the cleanup when it is removed.
- A `state` value of a store is changed through the functions of its file. Settle [how a block body of another file calls them](Change%20a%20private%20value%20of%20another%20file%20from%20a%20block%20body.md) first: every event handler with a block body needs it.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
