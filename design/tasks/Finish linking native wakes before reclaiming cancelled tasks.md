---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [native, tasks, concurrency, ownership, cancellation]
---

# Finish linking native wakes before reclaiming cancelled tasks

The [native executor probe](../reviews/repros/alpha-workers/queue.c) pauses the first producer between changing the tail and publishing the forward link. A second producer finishes a worker call. Cancelling that call can dispose of its frame while its wake is queued. A drain can stop at the missing link and cannot prove that the queue no longer holds the frame.

Build the probe using the runtime include path and [executor test options](../../packages/codegen-llvm/runtime/test/run.sh). The `gap` case on the base and `162c9a474` reports two ready tasks including a disposed call. The control reports only one, with no disposed call. Require the latter in both cases. The probe retains storage after disposal for inspection. Ensure a cancelled entry cannot be reclaimed while still reachable by a producer or consumer. Preserve progress when a producer is delayed.
