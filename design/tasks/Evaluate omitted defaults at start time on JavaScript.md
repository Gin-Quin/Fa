---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Check pattern binding errors through function values]]", "[[Generate awaited parameter defaults in the correct JavaScript instance]]", "[[Require explicit arguments for suspending defaults on started calls]]"]
tags:
  - javascript
  - concurrency
  - tasks
---

# Evaluate omitted defaults at start time on JavaScript

**A kept start on JavaScript delays an omitted default until its first turn.**
In [this creation example](../reviews/repros/safety4-before/created.fa), cancelling the task before it runs skips the default's call to `create()`. Native prints `new` before `cancelled`, Bun only `cancelled`. Bind defaults at task creation, as required by [concurrency](../../documentation/advanced/concurrency.md).

[Supply an argument and omit a default that reads it](../reviews/repros/alpha-collection/start-default-order.fa). At `e4f44c5b2`, Bun and Node print `bind 4, bound, other, bind 4, body 4 4`. Expect `bind 4` twice before `bound`, followed by `other` and `body 4 4`, as on native O0 and O3. Repeat with both parameters omitted, an explicit second argument, a synchronous body and cancellation before the first turn. Plain calls still bind once in source order. Keep the creator responsible for [binding failures](Handle%20failing%20defaults%20before%20scheduling%20a%20task.md). Preserve the order of effects when [awaiting the start immediately](Preserve%20ready%20order%20for%20immediately%20awaited%20starts.md).
