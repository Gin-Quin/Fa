---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-5, tasks, cancellation]
ids: []
depends-on: ["[[Implement language level 4]]"]
---

# Implement language level 5

**Completed on 28 December 2026** · [Verification](../journal.md#level-5-complete) · [Language](../../documentation/advanced/concurrency.md)

[Async functions, tasks and cancellation](../../conformance/level-5/) run in the interpreter, on Bun and in native code.

```sh
cargo run -p fa -- run conformance/level-5/combinators/all.fa
cargo run -p fa -- run --target=native conformance/level-5/combinators/all.fa
```

## Where each part is

| Part | Design |
| --- | --- |
| Which calls wait, what a task receives, its errors, module values between two turns | [Checker](../checker.md#9-level-5) |
| The places that a task uses until it ends | [Loans of tasks](../lowering.md#loans-of-tasks-and-observers) |
| Turns, cancellation, detached tasks, order of destruction | [IR](../intermediate-representation.md#35-tasks) |
| Coroutines and the runtime of native programs | [Native code](../native-code.md#functions-that-wait) |
| Generators and the runtime of JavaScript | [JavaScript output](../javascript-output.md#37-tasks) |
| The choices that a reader could question | [Decisions](../decisions.md#tasks-and-workers) |

## Verification

- Each program of [`conformance/level-5/`](../../conformance/level-5/) runs on the interpreter, on Bun in two styles, and in native code without and with optimization. The [IR programs](../../conformance/ir/level-5/) also run with a runtime that finds leaks.
- The folders `cancel`, `errors` and `resources` cover the end of a suspended task: completion, failure and cancellation, with the order in which its resources are destroyed.
- Random programs, in Fa and in the IR, compare the engines on starts, waits, cancellations and lent places.

## Left for later

- Workers, pools, channels, locks, atomics and parallel iterations wait for [level 7](Implement%20language%20level%207.md). They are `E-LEVEL-1` today.
- The option `asynchronous` of the build configuration and the check of blocking calls for a web target (`CONC010`) are not planned yet. They need a target without blocking timers.
- Three [safe programs that the checker refuses](Accept%20more%20safe%20references%20and%20effects.md) were found on the way. None needs a task.
