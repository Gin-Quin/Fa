---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, checks, targets, incremental]
depends-on: ["[[Propagate blocking requirements through import cycles]]"]
---

# Preserve the execution mode through synchronous helpers

[A synchronous helper starts a timer task](../reviews/repros/alpha-bindings/mode/helper/application/main.fa) in an asynchronous [package](../reviews/repros/alpha-bindings/mode/helper/package.fa). At `8cf0cddbc` both package checks report `CONC010` twice on `launch()`, advising the caller to wait on a synchronous function.

Keep the [calling mode](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) through a synchronous helper. Accept that deferred start on web and wasm. Calling an async wrapper without `await` enters blocking execution and must still report the unavailable timer. Cover multiple helpers, imported calls, ordinary async calls, nested starts and a caller changing between the two modes on edit.
