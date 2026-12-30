---
status: backlog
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

Changing the body of a price calculation can change a receipt even when the caller still type-checks. Let [fa test](../../documentation/architecture/testing.md) explain which tests need to run again after an edit.

## Acceptance

- Track what can change each test's result separately from what can change its type check. Include transitive calls, module initialization, generated code, supplied functions, test helpers and compile-time files.
- Reuse only successful results with known inputs. Rerun new, failed or interrupted tests and tests with uncontrolled inputs such as a live clock, network or foreign call. Include target, options and property trial settings in the decision.
- Respect explicit selection, offer a full run and show why each test ran or was skipped. Fall back to running the affected group when a dependency is uncertain.
- Compare selected and full runs across a sequence of edits in a workspace on Bun and native. Include a private body edit that breaks a distant test, an unrelated test that stays cached and a deleted test. Check failures and exit status.

[Blood · Incremental checks and test selection](https://github.com/anomalyco/blood/blob/dev/README.md)
