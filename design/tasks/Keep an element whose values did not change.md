---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [checker, level-6, components, performance]
ids: []
depends-on: ["[[Implement components]]"]
---

# Keep an element whose values did not change

A list of elements is computed again when what it reads changes, and each instance that stays receives its new element. A property that is a text or a number is then compared, and nothing follows when it is equal. A property that is an object or a collection is not compared, as everywhere in [reactivity](../../documentation/advanced/reactivity.md), so a `watch` block that reads it runs again for every row of the list.

An element could tell whether the values that it copied are the ones of the previous element, when they can be compared. Measure first, on a list of a few hundred rows whose items are objects, what the useless runs cost.

The result must stay the same as today for a value that changed, and `watch` blocks must not run for an equal one.
