---
status: done
priority: P1
milestone: alpha
area: Tasks
tags: [native, tasks, concurrency, cancellation, ownership]
---

# Unlink a cancelled native wake exactly once

[Cancel a suspended receiver after a worker sends to it](../reviews/repros/alpha-workers/receive/main.fa). A blocking call orders the delivery and cancellation. On `1a904fba1` and `162c9a474`, native prints `before` and reports a deadlock instead of printing `after`. The same sequence with a local send works.

Dropping the task and destroying the wait can both remove the same entry. The [queue probe](../reviews/repros/alpha-workers/unlink.c) leaves another root queued. In each of `channel`, `channel drained`, `blocking` and `blocking drained`, it reports zero ready, zero woken and no queued root. All three should be one. Build with the native runtime include path and the [executor test options](../../packages/codegen-llvm/runtime/test/run.sh).

Consume queue membership once across cancellation and wait destruction. Preserve unrelated ready tasks, the original queue order, and any remote delivery racing with cancellation.

The [native executor probe](../reviews/repros/alpha-workers/queue.c) pauses the first producer between changing the tail and publishing the forward link. A second producer finishes a worker call. Cancelling that call can dispose of its frame while its wake is queued. A drain can stop at the missing link and cannot prove that the queue no longer holds the frame.

Build the probe using the runtime include path and [executor test options](../../packages/codegen-llvm/runtime/test/run.sh). The `gap` case on the base and `162c9a474` reports two ready tasks including a disposed call. The control reports only one, with no disposed call. Require the latter in both cases. The probe retains storage after disposal for inspection. Ensure a cancelled entry cannot be reclaimed while still reachable by a producer or consumer. Preserve progress when a producer is delayed.

A wake must become visible as a complete entry. The destination alone consumes the membership. Before freeing a cancelled frame, exclude its producer and remove any remaining delivery once. Check the same rule for a channel in either direction, mutex handoff, blocking operations, direct workers, pool jobs and a room reservation passed on to another submitter. Keep the two probes above as reproductions against `162c9a474`.
