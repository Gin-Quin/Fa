---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, cancellation, ownership, references, checks]
---

# Keep task loans until cancellation actually runs

[Start cancellation and immediately replace the pool](../reviews/repros/alpha-workers/ownership/start-cancel.fa). On `5fff5e1ba` the standalone checker accepts the replacement. Without the started cancellation it reports `REF013`. Direct `waiting.cancel()` before replacement is valid.

Creating a task to [cancel another task](../../documentation/advanced/concurrency.md#cancelling-a-task) does not prove that the cancellation has run. Retain the original loan until the task certainly ends. Keep possible cancellation in the analysis of freshness. Check multiple borrowers, cancellation on one branch and ordinary synchronous cancellation.
