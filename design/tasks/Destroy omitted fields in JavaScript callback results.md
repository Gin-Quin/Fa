---
status: todo
priority: P2
area: Calls
tags:
  - javascript
  - ownership
  - types
  - calls
---

# Destroy omitted fields in JavaScript callback results

**A JavaScript callback returning a wider record skips destruction of omitted resource fields.**
In `design/reviews/repros/safety5-reduce/omitted.foreign.fa`, a step returning `Pair` is used as a callback returning `Total`. Bun prints the correct total and destroys each accumulator once, but it never destroys the omitted siblings 101 and 102. Apply the result projection when adapting the callback, as native does.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
