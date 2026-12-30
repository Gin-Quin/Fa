---
status: backlog
priority: P2
milestone: alpha
area: CLI
tags: [cli, tests, properties, library, blood]
ids: []
depends-on:
  - "[[Run test blocks with fa test]]"
  - "[[Run packages, scripts and tests]]"
---

# Generate and replay inputs for a test

A [test](../../documentation/architecture/testing.md) can check that reading back a list written as JSON gives the original list. Let the author describe the inputs once and let `fa test` try many of them. A failure on another machine must be easy to repeat.

## Acceptance

- Supply generators for bounded integers, strings and arrays in Fa. Include empty values and the ends of ranges. Show how to combine generators for a record and how to set a trial limit.
- Give each trial a reproducible sequence of choices independent of test order. Start each trial with fresh test state and release its resources on failure.
- Report the test, failing input, assertion location and a command that replays just that trial. Reject incompatible replay data with a diagnostic.
- On Bun and native, compare the inputs for the same seed. Show a passing JSON round trip and a faulty decoder that loses the last item. Replay the failure after adding an unrelated test and check the exit status.

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
