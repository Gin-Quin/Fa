---
status: backlog
priority: P2
milestone: beta
area: Library
tags: [library, tests, files, requirements, blood]
ids: []
depends-on:
  - "[[Require services for files, HTTP and time]]"
---

# Test file operations in memory

Run the [file counter](../../documentation/operations/files.md) against a directory supplied by the test. The test should be able to inspect the result and make the next write fail, even on a machine with plenty of free space.

## Acceptance

- Supply an isolated file tree with an initial directory, text and bytes. Implement the file and directory operations through the same provider interface as the host.
- Run a common set of [file examples](../../conformance/level-7/files/) against memory and a temporary directory on Bun and native. Compare sorted listings, moves, append, invalid UTF-8 and typed errors with their paths.
- Let a test fail a chosen operation before it changes the tree. Fail the second write, check the error and the previous contents, then retry successfully. Expose the order of operations for assertions.
- Run two tests using the same path. Verify that neither can see the other tree or reach a host file on a miss.

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
