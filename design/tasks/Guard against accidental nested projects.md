---
status: backlog
priority: Non classée
milestone: beta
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
