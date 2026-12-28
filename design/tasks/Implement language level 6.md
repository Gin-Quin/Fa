---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-6, reactivity]
ids: []
depends-on: ["[[Implement language level 5]]"]
---

# Implement language level 6

**Completed on 28 December 2026** · [Verification](../journal.md#reactivity-of-level-6-complete) · [Language](../../documentation/advanced/reactivity.md)

[State, derived values and `watch` blocks](../../conformance/level-6/) run in the interpreter, on Bun and in native code. [Components](Implement%20components.md), the other half of the level, come next.

```sh
cargo run -p fa -- run conformance/level-6/watch/one-run.fa
cargo run -p fa -- run --target=native conformance/level-6/watch/one-run.fa
```

## Where each part is

| Part | Design |
| --- | --- |
| What an observer holds, facts between two runs, how a derived value is computed | [Checker](../checker.md#10-level-6) |
| The places that a live observer reads | [Loans of observers](../lowering.md#loans-of-tasks-and-observers) |
| Which changes and reads notify, and the parts they name | [Reactivity pass](../lowering.md#reactivity-pass) |
| Sources, runs, their order and their cleanup | [IR](../intermediate-representation.md#36-reactivity) |
| The graph of the native runtime, shared with the interpreter | [Native code](../native-code.md#sources-and-observers) |
| The helpers of generated JavaScript | [JavaScript output](../javascript-output.md#38-observers) |
| The choices that a reader could question | [Decisions](../decisions.md#reactivity-and-components) |

A program without observers pays nothing. The [pass](../lowering.md#reactivity-pass) adds a source only to a place that an observer can read, and leaves the other functions as they are.

## Verification

- Each program of [`conformance/level-6/`](../../conformance/level-6/) runs on the interpreter, on Bun in two styles, and in native code without and with optimization. A block prints at each run, so a missing run and a run too many both show.
- The [IR programs](../../conformance/ir/level-6/) check the graph alone, also with a runtime that finds leaks.
- [Random programs](../journal.md#reactivity-of-level-6-complete) are compared with a model written from the documentation, then between the engines.

## Left for later

- [Components](Implement%20components.md).
- A function with a block body can't [change a private value of another file](Change%20a%20private%20value%20of%20another%20file%20from%20a%20block%20body.md), so a store with a `state` value is used through single expressions.
