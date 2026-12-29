---
status: backlog
priority: P4
milestone: beta
area: Compiler
tags: [compiler, cli, diagnostics]
ids: []
---

# Report an error of a shared file once

`fa check` of a package checks its application, each script and each test file in turn. An error of a file of the library that several of them use is written once for each. Write each diagnostic once for the whole command, in `packages/cli/src/commands/sources.rs`.
