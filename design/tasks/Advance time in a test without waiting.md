---
status: backlog
priority: P2
milestone: beta
area: Library
tags: [library, tests, time, concurrency, requirements, blood]
ids: []
depends-on:
  - "[[Require services for files, HTTP and time]]"
  - "[[Implement language level 5]]"
---

# Advance time in a test without waiting

Test a one-minute retry delay without spending a minute waiting. Replace both [the clock](../../packages/std/library/time/now.fa) and the waits used by `std.time.sleep` so the result is independent of the speed of the machine.

## Acceptance

- Let a test fix the starting date, advance the elapsed time and inspect the next deadline. Changing the date alone must leave a pending delay intact.
- Check the instant before a deadline, the deadline itself and two waits due together. Specify a repeatable order for ties and how a zero delay gives other tasks a turn.
- Cancel a sleeper before it wakes. Verify that it leaves no timer behind and that a second test starts with its own clock.
- Compare the event trace on Bun and native. Verify that the simulated run registers no host timer. Keep a separate [live clock test](../../conformance/level-7/time/now.fa).

[Blood · Tasks and virtual time](https://github.com/anomalyco/blood/blob/dev/docs/guide/concurrency.md)
