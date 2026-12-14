---
status: backlog
priority: Non classée
milestone: alpha
area: CLI
tags:
  - tooling
  - cli
ids:
- C4
---

# Handle broken output pipes

Avoid a panic if the consumer closes the pipe while `fa help` is writing.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), C4.
