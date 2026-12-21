---
status: backlog
priority: P3
milestone: alpha
area: Checker
tags: [checker, level-1, functions, design]
ids: []
---

# Decide the level for default arguments

Reconcile [the IR plan](../intermediate-representation.md#6-what-the-later-levels-add) with the checker’s handling of omitted arguments. Object field defaults already work.

## Acceptance

- Choose between levels 1 and 2 for direct calls. Record when the caller evaluates defaults relative to written arguments and precondition checks.
- Link a follow-up from the chosen level with a missing argument, an explicit override and a failing default.
