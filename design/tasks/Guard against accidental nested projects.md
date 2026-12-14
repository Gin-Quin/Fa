---
status: backlog
priority: Non classée
area: CLI
tags:
  - tooling
  - cli
ids:
- C6
---

# Guard against accidental nested projects

Check `fa new` inside a package and at a workspace root. Protect the enclosing project from invalid nesting.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), C6.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
