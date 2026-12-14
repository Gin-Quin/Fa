---
status: todo
priority: P4
area: Reactivity
tags:
  - javascript
  - closures
  - reactivity
---

# Treat stored state captures as snapshots on JavaScript

**A stored closure over a state value still tracks its original source on JavaScript.**
In [stored-state.fa](../reviews/repros/safety4-observers/stored-state.fa), reading a stored function's copy should print `read 0` once. Bun prints it again after `step` changes. Native prints it once. The JavaScript closure keeps the value but still tracks the original source.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
