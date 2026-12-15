---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, checks, targets, incremental]
depends-on: ["[[Settle inferred errors on recursive calls]]"]
---

# Propagate blocking requirements through import cycles

[Call an async function without `await`](../reviews/repros/alpha-bindings/mode/cycle/application/main.fa) through alternating [right](../reviews/repros/alpha-bindings/mode/cycle/library/right.fa) and [left](../reviews/repros/alpha-bindings/mode/cycle/library/left.fa) modules. The last call waits on a timer. At `8cf0cddbc` both checker paths accept the [package](../reviews/repros/alpha-bindings/mode/cycle/package.fa). Exchanging the module names gives `CONC010` for web and wasm. At 14, 32 and 64 calls both orders lose both errors. No parameter defaults are involved.

Propagate the [blocking requirement](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) to the plain call in either order. Keep the two diagnostics there, once per unsupported target. Test a timer replaced with a ready result and back, a deferred start in the cycle, separate callers, aliases and changes of entry order. Compare fresh analysis with an update through an unchanged intermediate module.
