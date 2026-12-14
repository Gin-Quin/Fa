---
status: backlog
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, unions]
---

# Preserve Range across JavaScript worker messages

In `design/reviews/repros/alpha-record-test/worker`, a worker receives a range beside a record with a `start` field. Native prints `true`. With [concrete record tests](Distinguish%20records%20from%20other%20JavaScript%20union%20members.md), Bun prints `false`. Structured cloning strips the `FaRange` prototype and `faRevive` does not restore it.

Preserve the runtime kind of a range through worker transport in both directions. Check both union alternatives, including nested values and a record with the same keys as a range.
