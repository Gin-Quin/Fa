---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, concurrency, tasks, closures]
---

# Run JavaScript pool submissions on the assigned worker

[Submit a synchronous helper](../reviews/repros/alpha-workers/drain/placement.fa) that increments an atomic and waits for a second increment. The caller releases it after submission. A time limit inside the helper makes the failure observable. There is no pool timeout. On `5fff5e1ba`, Bun and Node print 1 at both 500 and 1500 ms. Native prints 2 immediately at both optimization levels. Moving the handshake into a worker method makes all four runs print 2.

Run the whole [submitted function](../../documentation/advanced/concurrency.md#3-worker-pools) on its assigned worker. The caller must be able to proceed while work runs, including before the first method and between methods. Exercise local and imported functions, closures with captures, indirect choices, bound parameters, several methods, asynchronous waits and failures. Preserve worker state, copied and shared inputs, result types and error identity. Include ordinary web workers without assuming shared memory for jobs with no shared values. A job that calls its own worker must not wait behind itself.
