---
status: backlog
priority: P4
milestone: next
area: Library
tags: [library, tests, verification, concurrency, blood]
ids: []
depends-on:
  - "[[Explore every reachable state of a finite model]]"
  - "[[Run code on several threads]]"
  - "[[Reduce a failing test input]]"
---

# Check concurrent operations against a sequential model

Check whether a history of calls on a shared object is linearizable. For example, two workers can try to reserve the same last seat. The observed calls and answers must fit some sequential execution that respects the order of calls that did not overlap.

## Acceptance

- Record each operation's identity, arguments, invocation, completion and result. Define how pending calls and cancellation enter the check.
- Compare short histories against a sequential model. Accept either order of overlapping calls when the answers permit it. Reject two successful reservations of the last seat and a history that would require reversing two disjoint calls.
- Report a legal order or a reduced conflicting history that preserves paired events and the model's initial state. Replay the check from the history alone.
- Exercise the checker on recorded examples and histories from [workers](../../documentation/advanced/concurrency.md#2-workers). Distinguish a search cut short by a budget from an impossible history. State which histories were sampled.

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
