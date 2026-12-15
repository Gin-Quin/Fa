---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, workers, cancellation, tests]
---

# Stop expired native pool callbacks at a suspension point

Build the [warmed pool](../reviews/repros/alpha-workers/expired-settled/application/main.fa) with its [worker](../reviews/repros/alpha-workers/expired-settled/application/Member.worker.fa) as a package at `-O0` and `-O3`. Both analysis paths accept it on `8cf0cddbc`. The time limit is 300 ms. One method takes 900 ms. The caller observes a timeout, runs a replacement job and stays alive after shutdown to make any late effect visible. Both linked executables print `0`, `-1`, `43`, then two unexpected lines containing `1`. The last two lines come from the expired callback after `await Task.settled(…)`.

[Cancellation is cooperative](../../documentation/advanced/concurrency.md#cancelling-a-task). A [pool timeout](../../documentation/advanced/concurrency.md#3-worker-pools) must stop the expired callback at a suspension point. The expected lines are `0`, `-1` and `43` only. Keep the replacement independent. Finish cleanup of already executing work exactly once. Replacing `slow` by `total` must print `0`, `1`, `1`, `7` and `43`. Also check a single method and a callback reporting just the number of outcomes. Use a controlled wait to test cancellation on each side of delivery.

Check [slot retirement](Retire%20a%20timed%20out%20native%20pool%20slot%20before%20replacing%20it.md) and [late result rejection](Expire%20late%20native%20worker%20results%20when%20the%20caller%20is%20busy.md) separately. A timely timeout and fresh replacement can coexist with a resumed callback.
