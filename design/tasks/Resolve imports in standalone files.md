---
status: backlog
priority: Non classée
milestone: alpha
area: CLI
tags:
  - tooling
  - cli
ids:
- S1
---

# Resolve imports in standalone files

Resolve `@import` in standalone files. The reported `META010` suggests running `fa check`, which fails in the same way.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), S1.
