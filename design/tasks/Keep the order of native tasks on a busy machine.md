---
status: todo
priority: P4
milestone: alpha
area: Tests
tags: [tests, native, concurrency]
ids: []
depends-on: []
---

# Keep the order of native tasks on a busy machine

A loop of a task gives its turn [when the turn has lasted 4 ms](../intermediate-representation.md#turns). A program that the system suspends for this time takes its turns in another order, so a program of the [test suite](../../conformance/README.md) that announces an order can fail on native when the machine is busy. `modules/level-6/tasks-of-components` failed this way on 31 December 2026, then passed on a calm machine.

[The tests of JavaScript](../../packages/driver/tests/conformance.rs) replace the limit in the generated text. The native limit is a constant of [the runtime](../../packages/native-runtime/src/tasks.rs), which the tests can't change.
