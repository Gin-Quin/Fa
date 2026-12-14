---
status: backlog
priority: Non classée
milestone: alpha
area: CLI
tags:
  - tooling
  - cli
ids:
- P3
---

# Preserve package context when running a file

Running a non-script file such as `fa run application/main.fa` loses access to the package library.

Cover this finding with a CLI test. See the [tooling audit](../reviews/tooling-2026-11-17.md#findings-in-detail), P3.
