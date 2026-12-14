---
status: backlog
priority: Non classée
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

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
