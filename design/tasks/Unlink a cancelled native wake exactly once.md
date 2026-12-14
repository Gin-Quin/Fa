---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [native, tasks, concurrency, cancellation]
---

# Unlink a cancelled native wake exactly once

[Cancel a suspended receiver after a worker sends to it](../reviews/repros/alpha-workers/receive/main.fa). A blocking call orders the delivery and cancellation. On `1a904fba1` and `162c9a474`, native prints `before` and reports a deadlock instead of printing `after`. The same sequence with a local send works.

Dropping the task and destroying the wait can both remove the same entry. The [queue probe](../reviews/repros/alpha-workers/unlink.c) leaves another root queued. In each of `channel`, `channel drained`, `blocking` and `blocking drained`, it reports zero ready, zero woken and no queued root. All three should be one. Build with the native runtime include path and the [executor test options](../../packages/codegen-llvm/runtime/test/run.sh).

Consume queue membership once across cancellation and wait destruction. Preserve unrelated ready tasks, the original queue order, and any remote delivery racing with cancellation.
