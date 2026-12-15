---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, tasks, concurrency, workers, checks]
---

# Keep module handles borrowed by pending tasks

[Start a zero-argument function using a module pool](../reviews/repros/alpha-workers/ownership/module-pool-started.fa) or [a block using a module worker](../reviews/repros/alpha-workers/ownership/module-worker-block.fa), then stop the handle before awaiting the task. The standalone checker accepts either form with either handle on `5fff5e1ba`, at the top level and inside a function. Bun and Node stop with code 101. Native hangs for pools and prints 42 for workers at both levels. Awaiting before shutdown prints 42 on all four builds.

The [lifetime of a worker handle](../../documentation/advanced/concurrency.md#using-workers) must cover these uses even without an explicit argument or a declared write. Check direct and transitive reads, qualified paths, shutdown, moves and replacement. Protect only the affected place. Preserve concurrent calls, unrelated writes and stopping the handle after all its users end, including [module worker calls](../../packages/analyzer/tests/cases/advanced/14-async/lend-module-value-worker.fa).

Distinguish these missing reads from [the ordinary loan check](Prevent%20pool%20shutdown%20while%20a%20submitter%20still%20needs%20it.md) and the existing [conservative module pin](Track%20module%20reads%20of%20top-level%20started%20blocks.md).
