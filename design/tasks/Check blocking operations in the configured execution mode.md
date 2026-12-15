---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, checks, targets, incremental]
---

# Check blocking operations in the configured execution mode

[Disable asynchronous execution](../reviews/repros/alpha-bindings/mode/forced/package.fa) for [a start with a timer in its default](../reviews/repros/alpha-bindings/mode/forced/application/main.fa). At `8cf0cddbc` both package checks succeed without a diagnostic. In [synchronous execution](../../documentation/advanced/concurrency.md#synchronous-programs) the selected timer must run in blocking mode, which is unavailable on web and wasm.

Use the effective setting before diagnosing and emitting the call. Require `CONC010` for unavailable blocking operations and retain `WCONC001` for a forced synchronous start. Check configuration and command-line overrides on a file and package, regular and streamed builds, one and several targets, and a mode edit without a source change. Preserve deferred execution in asynchronous mode.
