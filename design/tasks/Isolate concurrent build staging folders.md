---
status: backlog
priority: Non classée
area: CLI
tags:
  - concurrency
  - tooling
  - cli
ids:
- W2
---

# Isolate concurrent build staging folders

Concurrent builds share `<output>.partial`. Give each build its own staging directory.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), W2.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
