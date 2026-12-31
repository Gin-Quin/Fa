---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-7]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Implement language level 7

The level holds subjects that need little from each other. The owner accepted this order on 29 December 2026: what a program needs to talk to another one comes before what makes it faster.

1. **[Iterators](Read%20collections%20with%20iterators.md)**, and [the blocking calls that a page can't make](Refuse%20a%20blocking%20wait%20in%20a%20page.md).
2. **[Compile-time evaluation](Evaluate%20code%20at%20compile%20time.md)**, then [JSON](Read%20and%20write%20JSON.md), which reads the fields of a type.
3. **[Foreign code](Call%20C%20functions.md)**, then [files and HTTP](Read%20files%20and%20use%20the%20network.md). A server and a page can then talk to each other.
4. **[Pools and relations](Store%20objects%20in%20pools.md)**.
5. **[Threads](Run%20code%20on%20several%20threads.md)**: workers, channels, locks and parallel loops. All are written, and the owner answered the last questions on 31 December 2026.
6. **[Columnars](Store%20objects%20by%20column.md)**, moved after the threads on 30 December 2026: they only make a program faster. Done on 31 December 2026.

Each step is complete before the next one opens: specification, three engines, tests, review. Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
