---
status: done
priority: P2
milestone: beta
area: CLI
tags: [cli, tests, incremental, driver, blood]
ids: []
depends-on:
  - "[[Reuse compilation results between commands]]"
  - "[[Run packages, scripts and tests]]"
---

# Run the tests affected by an edit

Changing the body of a price calculation can change a receipt even when the caller still type-checks. `fa test` of the [compiler written in Fa](../../compiler/README.md) remembers the tests that passed, and [only runs those that an edit can change](../incremental-compilation.md#tests-that-are-not-run-again).

## Acceptance

- [x] The key of a success covers the code that the test can reach: functions, module values, layouts, and the target, the options and the tools of a native program.
- [x] Only a success is kept. A test that can read a file, the clock, the network, another process or the environment, or that calls C, runs every time.
- [x] `--all` runs everything, and `(cached)` follows a test that was not run.
- [x] The tests whose result only depends on their code run at the same time, and the test files of a source root are one program.
- [x] A continuous integration can [restore the cache](../../documentation/architecture/testing.md#continuous-integration). The one of this repository does it for the tests of the compiler.
- [x] Random edits compare the tests run with the cache and without, on Bun and native.

[Blood · Incremental checks and test selection](https://github.com/anomalyco/blood/blob/dev/README.md)
