---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, workers, ownership]
---

# Retire a timed out native pool slot before replacing it

A [timed out pool job](../../documentation/advanced/concurrency.md#using-workers) can still be running when the caller receives the timeout. On `5fff5e1ba`, gate the old job, enqueue a successor and check the slot inside the timeout callback. The old worker can still own the slot at this point. A check that it has retired fails before the gate opens.

Retire the slot under the pool lock before publishing the timeout or starting a replacement. The successor must see fresh state and the old worker must never take another job. Let that worker finish its own cleanup once, even if the caller exits first. Test completion winning the race, multiple slots, cancellation and nested inline submission. Keep user code outside the pool lock and preserve orderly shutdown.

[Let another worker shut down a pool while the caller handles the timeout](../reviews/repros/alpha-workers/retire/main.fa). On `5fff5e1ba` and `dccd30143` the timeout fires and shutdown returns. A later unrelated worker reports a false deadlock at both levels instead of printing 43. Ordinary completion or beginning shutdown after the timeout prints 43. In a controlled overlap, shutdown joins a worker the timeout has already detached. The worker count ends at −1. Require one owner for final release, including a replacement started while shutdown is pending, and a balanced count after both finish.
