---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags: [reactivity, javascript, ownership, tasks]
---

# Flush synchronous JavaScript watches before dropping module values

In this [standalone program](../reviews/repros/alpha-lock/syncExit.foreign.fa), the destructor reads the value that the final watch should have replaced. At `5fff5e1ba`, Bun and Node print `old 42`, `reader 1 42`, `replace`. Native at both optimization levels prints `old 42`, `replace`, `reader 1 7`. Neither a mutex nor a started task is involved.

Apply the [module cleanup order](../../documentation/advanced/concurrency.md#javascript) to a synchronous top level too. Flush pending watches before dropping module values in reverse initialization order. Retain the ordering for asynchronous entry, detached tasks and errors. [Flushing a scheduled task at completion](Align%20JavaScript%20task%20completion%20and%20yield%20flushing.md) is a separate boundary.
