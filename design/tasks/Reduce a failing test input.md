---
status: backlog
priority: P2
milestone: alpha
area: Library
tags: [library, tests, properties, blood]
ids: []
depends-on:
  - "[[Generate and replay inputs for a test]]"
---

# Reduce a failing test input

If a test fails on a list of 200 actions, show the few actions that explain the failure. Keep the original case available for replay.

## Acceptance

- Try shorter sequences and simpler values in a stable order. Respect bounds and dependencies between choices, such as an index drawn from a previously generated array.
- Keep a candidate only if it reproduces the same failure. A different assertion, an invalid input or an unrelated error cannot replace it.
- Stop within a configurable budget. Print the smallest case found so far and a command that replays it directly. A budget of zero keeps the original case.
- Use an account that incorrectly accepts withdrawals after it is locked. Remove unrelated deposits and reads from a known failing trace, replay the reduced case on Bun and native, then show that the corrected account passes.

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
