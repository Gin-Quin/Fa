---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, jit, workers, concurrency, tests]
---

# Keep native JIT code alive through the last worker exit

Run [the expired computation](../reviews/repros/alpha-workers/drain/compute.fa) with its [worker](../reviews/repros/alpha-workers/drain/Member.worker.fa). From their directory run `FA_JIT=1 FA_JIT_TRACE=1 fa run --target=native -O0 compute.fa` and repeat with `-O3`. Expect 1, −1, 1, then exit 0. Check the trace for actual JIT execution. The caller handles the [timeout](../../documentation/advanced/concurrency.md#3-worker-pools) and reads fresh state on the replacement.

The three lines are correct even when the process later exits with status 139. In five trials per level this happened at both levels five times on `662f06065`, four times on `100928d0d`, and four times at O0 and five at O3 with the relocated Linux archive built at `0d4542476`. The same program passed all 12 runs with `FA_JIT=0` and all 40 executions of linked binaries across the two source builds. The 20 ms control prints 1, 42, 2 and passes all 12 JIT runs.

The caller can finish while the expired body still runs. Omitting explicit shutdown still fails in three of six runs on `100928d0d`. Delaying exit by 500 ms after shutdown avoids the failure in all six trials. Keep the executable code and data available through the last use without altering the required timeout, fresh slot or [shutdown behavior](Retire%20a%20timed%20out%20native%20pool%20slot%20before%20replacing%20it.md). Use a controlled handoff to exercise both orders and verify the exit status. Preserve prompt termination if an expired job does not return.

Also require a clean exit from a [completed parallel map](../reviews/repros/alpha-workers/drain/parallel.fa). Run it with `fa run --target=native parallel.fa`. The unqualified `fa check` also checks Bun and web, which correctly reject the native-only operation with `CONC001`. This program reads all three results before returning and has no explicit worker pool or timeout. In ten traced native JIT runs on `723e1a46f` each invocation printed 42, then five exited with status 139. On `0abbb79e2` four of ten did so. The four runs with JIT disabled and all twelve direct runs of the linked executables exited normally. Check completed parallel work separately from the expired worker case. The common exit symptom does not establish a common cause.
