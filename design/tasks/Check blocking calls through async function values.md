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

[Use the same value twice](../reviews/repros/alpha-bindings/two-modes/application/main.fa) with an [imported timer](../reviews/repros/alpha-bindings/two-modes/library/options.fa). Both checks at `8cf0cddbc` accept this package. The first call awaits the result. The second call requires `CONC010` for web and wasm. With the unsupported targets excluded, the required output is 1, 2, `done`. Bun and Node print 1, `done`, 2. Repeat with a field fallback that waits only when passed `none`.
