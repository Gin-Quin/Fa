---
status: backlog
priority: Non classée
milestone: release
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

Check the remaining documentation of unsupported flags (`--coverage`, `preview --profile`, `test --overflow-checks`). The README and installation page were updated in `ac9603b84`, including the installation page's coverage claim. Check the [coverage decision](Decide%20LCOV%20coverage%20support.md) when updating `--coverage`. The web-server guide needs [`std.http`](Implement%20the%20provisional%20std.http%20surface.md).

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), P5.
