---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, checks, targets, incremental]
depends-on: ["[[Preserve the execution mode through synchronous helpers]]", "[[Check pattern binding errors through function values]]"]
---

# Check blocking calls through async function values

[Call a typed local containing an async function](../reviews/repros/alpha-bindings/mode/value/application/main.fa) in this [package](../reviews/repros/alpha-bindings/mode/value/package.fa). At `8cf0cddbc` both checks accept the blocking call through `act`. Calling `load` directly reports `CONC010` for web and wasm.

Apply the same [target checks](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) at the invocation through a value. Merely storing the callable is valid. Cover a value returned from a function, forwarded through a parameter or callback and selected by a branch. Compare plain, awaited and started invocations. Changing which body supplies the value must update its callers.
