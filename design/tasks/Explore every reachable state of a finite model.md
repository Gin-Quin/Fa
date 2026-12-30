---
status: backlog
priority: P3
milestone: release
area: Library
tags: [library, tests, verification, models, blood]
ids: []
depends-on:
  - "[[Run test blocks with fa test]]"
---

# Explore every reachable state of a finite model

For a two-door airlock, opening either door must leave the other closed. A test author supplies the initial state, possible actions, transitions and invariant. A Fa library can then explore the reachable states and explain how a rule was broken.

## Acceptance

- Visit equivalent states once and retain enough information to print a shortest failing sequence. Use a stable action order so the same failure gives the same trace.
- Distinguish a counterexample, completed exploration and an incomplete search. Report states and transitions visited, limits reached and actions that never ran. A limit reached with work remaining cannot count as a proof.
- In [fa test](../../documentation/architecture/testing.md), reproduce the failure of an airlock that checks a door and opens it in separate steps. Replay the trace. Verify a corrected interlock, a cycle and a deliberately insufficient budget.
- Run the examples on Bun and native. Explain exactly what is established about the finite model and what remains to check against the program.

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
