---
status: backlog
priority: Non classée
area: Generics
tags:
  - javascript
  - collections
  - codegen
  - generics
---

# Generate nested key set loops on JavaScript

**On JavaScript, a nested `@for` over a key set generates nothing.**
The inner `@for name in inner { … }` of `design/reviews/repros/js-holds-task-once/nested-key-loops.fa` is absent from the `main.js` of `fa build --target=node`: Bun prints the four `done outer` and `done made`, never `done x`/`done y`; natively refused ("this @for over a key set is not supported by the native backend yet"). An accepted program loses code: generate it or refuse it. Two exposures of the same mechanism, not reproduced: a key's analysis (`instance.analyses[k]`, cloned by `check_for_each_key` before `finish_moves`) carries no `MOVE` flags, so `let moved = first` in a key body still drops `first` at the body's end; and `index_facts` (`codegen-js` `numbers.rs`), cached per module, is computed from a key's analysis when a key body asks first (`key_body` swaps `self.analysis`; `tasks.moved` is set aside there since js-holds-task-once).

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)
