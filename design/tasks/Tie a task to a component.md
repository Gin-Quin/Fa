---
status: backlog
priority: P2
milestone: beta
area: Compiler
tags: [checker, level-6, components, tasks]
ids: []
depends-on: ["[[Implement components]]"]
---

# Tie a task to a component

A component can't start a task that changes its own values. In `mount { start load() }`, `load` would write a `state` value that goes away with the component, so the compiler refuses it (`REF021`). A task kept at the top of the component reserves this value, and neither the tree nor an event handler can use it any more (`REF013`). It can only read the properties, and call the functions that the component received. The cleanup of a `mount` block can't cancel the task that the block started either.

Today, what a task changes is a [module-level `state` value](../../documentation/advanced/components.md#starting-an-application). It is shared by all the instances, which is wrong for a list where each row loads something.

An instance is already a task that ends with the component, and cancels what it started. A `start` in an event handler or in a `mount` block could belong to it. Decide with the owner:

- the word for it, if any, since a `start` whose task is not kept is detached everywhere else;
- how the places of the component are changed by two tasks that take turns, as module values are.
