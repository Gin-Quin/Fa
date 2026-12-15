---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, checks, targets, incremental]
depends-on: ["[[Preserve the execution mode through synchronous helpers]]", "[[Check pattern binding errors through function values]]"]
---

# Check blocking requirements only for selected parameter defaults

[Supply the parameter that would otherwise wait on a timer](../reviews/repros/alpha-bindings/mode/supplied/application/main.fa). Both checker paths at `8cf0cddbc` give `CONC010` for web and wasm in the [package](../reviews/repros/alpha-bindings/mode/supplied/package.fa), even though this plain call never reaches the timer.

Check the [blocking operations](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) reachable from the selected bindings and body. Passing 3 must build and print 3 on these targets. Omitting the argument must still report both errors. Prove the required callable entries exist on each target before permitting the call. Cover explicit absence, pattern fallbacks, supplied arguments that throw, forwarded generic helpers and callbacks. Repeat after changing a default and after moving the timer into the body.
