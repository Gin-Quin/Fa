---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-7, workers, concurrency]
ids: []
depends-on: ["[[Store objects in pools]]"]
---

# Run code on several threads

[The concurrency](../../documentation/advanced/concurrency.md) that is left after async functions, with the [design](../threads.md).

1. **Done on 30 December 2026**: [shared values](../../documentation/advanced/concurrency.md#shared-values) between the tasks of one thread, on every engine: `Mutex`, `Channel` and the atomics.
2. `for parallel` and `parallel()`, on native.
3. Workers and their pools, on native, Bun and in a page. Record the ownership rules for a value that crosses a thread.
