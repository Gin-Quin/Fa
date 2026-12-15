---
status: todo
priority: P2
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, calls, tests]
---

# Lower awaited operations on optional native handles

The standalone checker accepts an awaited [mutex lock](../reviews/repros/alpha-lock/lock-present.fa), [channel send](../reviews/repros/alpha-lock/send-present.fa) and [channel receive](../reviews/repros/alpha-lock/receive-present.fa) through a single optional receiver. At `5fff5e1ba` the native JIT and both native optimization levels fail to compile them, even with no watch and even when the receiver is absent. Bun and Node print `42`, `42` and `true` then `42`, respectively. The corresponding immediate operations through the same optional receiver already work natively.

Evaluate the receiver once. Skip arguments and the operation on absence. With a present channel, evaluate the item exactly once. Preserve the guard or item type on success, the optional result and the operation's errors. Cover presence and absence, including grouping, a side effect in the argument and a receiver replaced by a watch. Keep the lifetime rules for [a selected mutex](Keep%20the%20selected%20native%20mutex%20alive%20across%20a%20reactive%20flush.md) and [a selected channel](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md).

This failure is at the awaited invocation itself. The broader [optional chain work](Share%20optional%20chain%20lowering%20across%20engines.md) also covers access through additional members.
