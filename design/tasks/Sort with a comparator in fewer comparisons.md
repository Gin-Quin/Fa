---
status: backlog
priority: P2
milestone: alpha
area: Compiler
tags: [arrays, performance, compiler, javascript, native]
ids: []
depends-on: ["[[Call functions from collection operations]]"]
---

# Sort with a comparator in fewer comparisons

`items.sort((left, right) => …)` inserts each item by [adjacent exchanges](../lowering.md), so the time grows with the square of the length. On 26 December 2026, 20,000 items in reverse order take 3.4 s in `fa run --target=native` and 0.5 s on Bun. The [sort without a comparator](Order%20and%20sum%20arrays%20without%20callbacks.md) does not have the problem.

## Acceptance

- The number of comparisons grows with `n log n`, for example with a merge that keeps equivalent items in order.
- Every engine compares the same items in the same order, as [today](../../conformance/level-2/sort-callbacks.fa).
- A comparator that fails leaves a permutation of the original array. Items with a destructor are neither lost nor destroyed twice.
