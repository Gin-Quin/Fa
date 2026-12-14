---
status: backlog
priority: Non classée
area: CLI
tags:
  - tooling
  - tests
  - cli
ids:
- P5
- G1
---

# Verify documented command flags

Check the remaining documentation of unsupported flags (`--coverage`, `preview --profile`, `test --overflow-checks`). The README and installation page were updated in `ac9603b84`, including the installation page's coverage claim. The web-server guide needs `std.http`.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), P5.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
