---
status: done
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, ownership, reactivity]
---

# Keep the selected native mutex alive across a reactive flush

[Replace a mutex in a pending watch](../reviews/repros/alpha-workers/channel-replacement/lock.fa). The caller has evaluated the receiver of `await current.lock()` when the [pending watches run](../../documentation/advanced/reactivity.md). The first guard must see the selected value 42. A subsequent lock must see the new value 7. The standalone checker accepts the program.

On `5fff5e1ba` and `b18e88230`, Bun and Node print `replace`, 42 and 7. The native program exits 139 at `-O0`. It can print the right values at `-O3` but fails Valgrind at both levels. Keeping another handle to the original mutex or leaving the binding alone passes.

Protect the selected receiver before a flush can replace the last other handle. Cover immediate and contended acquisition, cancellation, destruction, a computed receiver and an existing owner. Transfer protection to the acquired guard exactly once. Compare [pending channels](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md), which can also own the waiting task.

[Selecting a record field](../reviews/repros/alpha-workers/channel-replacement/lock-field.fa) or adding parentheses around the receiver fails the same way on both revisions. [Returning the mutex from a function](../reviews/repros/alpha-workers/channel-replacement/lock-computed.fa) already works and prints `selected` once before `replace`. Preserve the evaluation order and the lifetime of that returned handle.

Bridge the interval from selection to the runtime's acquisition of its own reference. Preserve the existing lifetime of a returned temporary. The waiting acquisition and the guard already have a separate responsibility for the selected value. Require one destruction of the payload even on cancellation after handoff.
