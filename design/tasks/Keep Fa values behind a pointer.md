---
status: backlog
priority: P3
milestone: next
area: Compiler
tags: [foreign, ownership]
ids: []
depends-on: ["[[Call C functions]]"]
---

# Keep Fa values behind a pointer

[`Pointer.allocate(value)`, `pointer.value` and `pointer.free()`](../../documentation/advanced/foreign-code.md#values-of-fa-behind-a-pointer): a C library keeps a value of Fa that C can't hold, and gives it back to a callback. `pointer.value` is a reference to a place that nothing follows, so decide what the ownership pass knows about it. Also give the size of a type, which the calls of `malloc` and `qsort` write by hand today.
