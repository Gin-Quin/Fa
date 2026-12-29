---
status: done
priority: P2
milestone: beta
area: Compiler
tags: [checker, level-6, components, tasks]
ids: []
depends-on: ["[[Implement components]]"]
---

# Tie a task to a component

A `start` in the code of a component belongs to its instance: the task can change what the component declares, and is cancelled when the instance is removed. The [documentation](../../documentation/advanced/components.md#tasks) gives the rules, the [design](../components.md#5-implementation) says why, and the [tasks project](../../conformance/modules/level-6/tasks-of-components/main.fa) checks them on the three engines.

The two questions of this note were settled with the owner on 2026-12-29. There is no word for it, and the tasks take turns to change the places, as for module values.

Left out: a cleanup function that cancels a task started by its own block. The component keeps the task instead.
