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
2. **Done on 30 December 2026**: [parallel loops and functions](../../documentation/advanced/concurrency.md#1-parallel-iterations), on native: `for parallel` and `std.parallel`.
3. Workers and their pools, on native, Bun and in a page. Record the ownership rules for a value that crosses a thread. `Channel.receive` counts the waiting receivers before it takes a permit, which is only safe while no other thread can cancel one of them.
