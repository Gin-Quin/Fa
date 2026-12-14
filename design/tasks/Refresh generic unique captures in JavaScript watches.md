---
status: todo
priority: P4
area: Reactivity
tags:
  - javascript
  - ownership
  - generics
  - reactivity
---

# Refresh generic unique captures in JavaScript watches

**A watch over a generic unique value reads an old copy on JavaScript.**
In [generic-watch.foreign.fa](../reviews/repros/safety4-observers/generic-watch.foreign.fa), the watch should print `length 0 1` after clearing the array of handles. Bun prints `length 1 1`. The erased generic needs to know whether its concrete type is unique so that a watch can borrow a live binding. The hidden drop function alone does not distinguish an ordinary type with an empty destructor from every unique handle, and forwarding a generic composite can wrap the destructor.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
