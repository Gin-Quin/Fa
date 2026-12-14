---
status: backlog
priority: Non classée
area: Runtime
tags:
  - javascript
  - runtime
---

# Recognize typed pointers on Bun

**On Bun, `block is Pointer<Block>` is false for a pointer that isn't null.** `if block is Pointer<Block>` on the result of `malloc`: Bun prints `not a pointer`, native takes the branch (`design/reviews/repros/print-not-data-engines/pointer-is-javascript.foreign.fa`). The narrowing of `Pointer<T>?` on JavaScript.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
