---
status: backlog
priority: P3
milestone: release
area: Tooling
tags: [tooling, tests, concurrency, time, blood]
ids: []
depends-on:
  - "[[Advance time in a test without waiting]]"
  - "[[Generate and replay inputs for a test]]"
---

# Replay the order of tasks in a test

Two tasks can both observe a free seat before either reserves it. Let a test reproduce the sequence of [task turns](../../documentation/advanced/concurrency.md#tasks) that sold one seat twice.

## Acceptance

- Identify which choices the scheduler is free to make. Keep every ordering that Fa promises, including the point where a task can suspend. Drive waits with the test clock.
- Record the runnable tasks, the choices made and advances of time. Replay a recorded schedule independently of the speed of the host. Report the first incompatible step when a program changes.
- Show a failing reservation, a successful schedule and a corrected implementation. Cover cancellation and distinguish a stalled run from exhaustion of the step budget.
- Exercise the same scenario on Bun and native. Document which events the runner can control and how it reports a live input that prevents replay.

[Blood · Tasks and virtual time](https://github.com/anomalyco/blood/blob/dev/docs/guide/concurrency.md)
