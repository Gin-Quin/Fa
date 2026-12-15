---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, ownership, concurrency]
depends-on: ["[[Drain queued jobs when a JavaScript worker pool shuts down]]"]
---

# Shut down JavaScript worker pools when their owner is destroyed

[Move three jobs out of a block](../reviews/repros/alpha-workers/drain/scope.fa) and leave their pool behind. The jobs still print 1, 2 and 3. On `8cf0cddbc` count Node workers created and terminated by observing `Worker` construction and `terminate` calls. At `beforeExit` one worker is still live and there have been no termination calls. The same happens for a pool with just one completed job and a pool with no work. Explicit shutdown after the awaits terminates one worker and leaves none. Check both readable and minified output.

[The pool is unique](../../documentation/advanced/memory-management.md#unique-values). Shut down its workers once when the owner leaves scope, is replaced or is destroyed in an aggregate. Test success, failure and cancellation. A move transfers that responsibility. Avoid a second shutdown after explicit close. A borrow must leave the pool usable.

Preserve [all accepted jobs](Drain%20queued%20jobs%20when%20a%20JavaScript%20worker%20pool%20shuts%20down.md) when the owner leaves. Keep the results available to their new owners. Check [the last effect at return](Wait%20for%20admitted%20JavaScript%20pool%20work%20before%20shutdown%20returns.md) as well once both changes are active.
