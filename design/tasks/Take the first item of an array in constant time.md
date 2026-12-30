---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [collections, performance, native, javascript]
ids: []
depends-on: []
---

# Take the first item of an array in constant time

`items.take(0)` moves every item after it. A `Channel` without a capacity does it at each `receive()`, and so does the queue of a `Semaphore`, so a queue of 100,000 values costs a long move for each of them.

Two forms: a `Queue` in the library, as a ring over an array, or an array that keeps free room before its first item. Measure a channel with 100,000 waiting values on each engine before choosing.
