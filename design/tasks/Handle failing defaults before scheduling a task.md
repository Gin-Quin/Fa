---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Check pattern binding errors through function values]]", "[[Require explicit arguments for suspending defaults on started calls]]"]
tags: [tasks, concurrency, native, javascript, errors]
---

# Handle failing defaults before scheduling a task

[Start a call whose default throws](../reviews/repros/alpha-collection/start-default-failure.fa) with another task ready. At e4f44c5b2 both package checks warn W-ERR-2 on the creator's handler. Bun and Node print `other, body failed`. Native O0 and O3 print `body failed, other` and crash with exit 139. Without the sibling all four still select the wrong handler.

[Bind defaults in the creator](../../documentation/advanced/concurrency.md#tasks). Print only `binding failed`, release earlier owned inputs once and never schedule a failed creation. Preserve body errors at the join. See [[Evaluate omitted defaults at start time on JavaScript]] and [[Preserve ready order for immediately awaited starts]].

For native calls check the creation boundary before publishing a task, including unsuspended and blocking calls. Only successfully bound tasks can enter the queue. An earlier task must remain usable when the creator continues after handling the failure. If the handler returns from the enclosing scope, release that task normally. Require exactly one release of each previously bound owned input. Check the same error raised by the body before and after a wait. With either an integer or a string default, O0 and O3 at `8cf0cddbc` fail under Valgrind only when the default throws with the sibling ready. Supplying the argument avoids the failure.

Check early completion during binding too. A handler that returns from the declaration skips later defaults and the body. The successful result must remain available to a kept task. A detached task must release an unclaimed result once. Use a visible effect to distinguish the moment of binding from the first body turn, and handle cancellation separately from a declared error.
