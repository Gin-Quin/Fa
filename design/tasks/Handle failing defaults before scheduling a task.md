---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, native, javascript, errors]
---

# Handle failing defaults before scheduling a task

[Start a call whose default throws](../reviews/repros/alpha-collection/start-default-failure.fa) with another task ready. At e4f44c5b2 both package checks warn W-ERR-2 on the creator's handler. Bun and Node print `other, body failed`. Native O0 and O3 print `body failed, other` and crash with exit 139. Without the sibling all four still select the wrong handler.

[Bind defaults in the creator](../../documentation/advanced/concurrency.md#tasks). Print only `binding failed`, release earlier owned inputs once and never schedule a failed creation. Preserve body errors at the join. See [[Evaluate omitted defaults at start time on JavaScript]] and [[Preserve ready order for immediately awaited starts]].
