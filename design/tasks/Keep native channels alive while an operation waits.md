---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Keep native channel storage alive through wait withdrawal]]"]
tags: [tasks, native, concurrency, ownership, channels]
---

# Keep native channels alive while an operation waits

A [reader waiting on an empty channel](../reviews/repros/alpha-workers/channel-replacement/receive.fa) or a [writer waiting on a full channel](../reviews/repros/alpha-workers/channel-replacement/send.fa) must finish using the channel it started with. Replacing the module binding can remove the last other handle while the task is suspended. The replacement is independent of the pending operation.

On `1a904fba1` the output agrees with Bun, but the native memory checks fail during cancellation at both optimization levels. Keeping another handle or leaving the binding alone passes. This case needs neither a worker nor a queued notification. The reader also fails at `800260f04`.

Protect the selected channel before evaluating any later operand or flushing watches. After the operation registers, [the waiter needs storage](Keep%20native%20channel%20storage%20alive%20through%20wait%20withdrawal.md) through consumption or withdrawal. Keep genuine owners for their full lifetime. Release each temporary once. Exercise immediate and delayed operations, closure, reassignment, cancellation before and after delivery, and the lifetime of an owned item. Require clean native leak and Valgrind checks at both optimization levels and unchanged behavior of the replacement.

[Let a full channel own its waiting writer](../reviews/repros/alpha-workers/channel-replacement/owns-writer.foreign.fa). On `5f094ab1e`, replacing the last handle cancels the writer and prints `drop writer`. Treating the pending operation as another ordinary handle loses that destruction and leaks five blocks at both optimization levels. Preserve cleanup of buffered tasks and their pending operations even when they refer to their own channel. Check last release at reassignment and exit, a second owner, closure and draining. Distinguish the lifetime of the selected operation from ownership of the buffer.

[Two channels can each hold a writer blocked on the other](../reviews/repros/alpha-workers/channel-replacement/pair-replace.foreign.fa). On `5fff5e1ba`, replacing both in either order prints both drops but fails Valgrind. Closing both just before replacement gives the same error. Retaining both as ordinary handles loses both drops and leaks nine blocks at both levels. Draining both tasks before replacement or giving the closed writers a turn first works in both implementations. Preserve all drops without requiring a yield from the caller.

[Receive an available item](../reviews/repros/alpha-workers/channel-replacement/channel-read.fa) or [send into a free slot](../reviews/repros/alpha-workers/channel-replacement/channel-write.fa). Both operations are ready. A pending watch can still rebind the last other handle after receiver selection. On `5fff5e1ba`, Valgrind reports errors at both levels. Bun, Node and the initial change in `b18e88230` print `true`, `replace`, 42 and `none` for the reader, and `replace` and `none` for the writer. Keep this behavior when solving the buffered task case. Check [the same boundary for locks](Keep%20the%20selected%20native%20mutex%20alive%20across%20a%20reactive%20flush.md).

Keep both destruction orders required by the [receiver and temporary rules](../../documentation/advanced/memory-management.md#lifetimes-and-destruction). On `5fff5e1ba`, [a borrowed receiver](../reviews/repros/alpha-channels/closed-pending.foreign.fa) prints `drop buffered`, `replaced`, `drop pending`, `closed` with or without parentheses. [A returned handle](../reviews/repros/alpha-channels/pending-computed.foreign.fa) keeps the buffer through the operation and prints `replaced`, `drop pending`, `drop buffered`, `closed`. [A surviving owner](../reviews/repros/alpha-channels/pending-alias.foreign.fa) can still read the buffered item after the handler returns. Both native levels agree. Require these exact sequences and clean memory checks in each case.
