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

The [level 1 review](Review%20the%20level%201%20implementation%20notes.md) covers single-file programs and the two active engines. Continue with module boundaries, name lookup and function values when [level 2](Implement%20language%20level%202.md) adds them.

## Acceptance

- Trace implementation claims to the current component designs and tests. Distinguish the language specification from the behavior available on each target.
- Replace obsolete file references and label future work clearly. Follow the [documentation conventions](../../documentation/README.md#implementation-details).
- Run the website checks for every revised group of pages.
