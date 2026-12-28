---
status: backlog
priority: Non classée
milestone: alpha
area: Documentation
tags: [documentation, levels]
ids: []
---

# Revise the implementation notes of the documentation

Review each `:::implementation` section as its [language level](../compiler-architecture.md#language-levels) reaches the active engines.

## Progress

- [Level 1](Review%20the%20level%201%20implementation%20notes.md) covers single-file programs and the two active engines.
- [Level 2](Review%20level%202%20diagnostics%20and%20implementation%20notes.md) covers modules, generics, methods, function values, patterns, collections and project commands.
- [Level 3](Review%20level%203%20diagnostics%20and%20implementation%20notes.md) covers ownership, references, effects, requirements, destruction and recursive types.
- [Level 5](Implement%20language%20level%205.md) covers async functions, tasks and cancellation. The notes about threads describe level 7.
- [Level 6](Implement%20language%20level%206.md) covers reactivity. The notes about components wait for [their task](Implement%20components.md).

## Acceptance

- Trace implementation claims to the current component designs and tests. Distinguish the language specification from the behavior available on each target.
- Replace obsolete file references and label future work clearly. Follow the [documentation conventions](../../documentation/README.md#implementation-details).
- Run the website checks for every revised group of pages.
