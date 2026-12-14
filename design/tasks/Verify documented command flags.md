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
