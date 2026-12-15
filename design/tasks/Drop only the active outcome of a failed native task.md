---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, tasks, native, errors, tests]
---

# Drop only the active outcome of a failed native task

[Leave a throwing task unclaimed](../reviews/repros/alpha-task-results/failed-result.foreign.fa) after it finishes, then repeat with a success. The [blocking version](../reviews/repros/alpha-task-results/failed-blocking.foreign.fa) needs no suspension in the caller. At `699e69655` native O0 and O3 print `end -1`, `drop 0`, `end 7`, `drop 7`. Bun and Node omit the spurious `drop 0`. The failed task never made a ticket. The successful task made exactly one.

[Cancel a caller before joining](../reviews/repros/alpha-task-results/cancel-join.foreign.fa). The failed child again causes a native `drop 0`. Preserve the caught error for the live caller, destruction of ticket 1 before cancellation completes, and the read followed by a single destruction of ticket 2.

Release exactly the outcome held by the [task](../../documentation/advanced/concurrency.md#cancelling-a-task). A failed result owns only its error. A successful result owns only its value. A caller that has taken the outcome assumes its destruction. Check the same rule for detached work and pool jobs wherever they share the cleanup. Observe destructor calls as well as running the memory checks.
