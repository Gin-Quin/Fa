---
status: backlog
priority: Non classée
area: CLI
tags:
  - javascript
  - tooling
  - cli
ids:
- L1
---

# Batch Bun minification across modules

Release builds invoke Bun once per module. The audit measured 29 seconds for 600 files. Recheck the cost after batching.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), L1.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
