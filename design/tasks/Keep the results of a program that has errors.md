---
status: backlog
priority: P3
milestone: release
area: Compiler
tags: [compiler, incremental, checker, diagnostics]
ids: []
depends-on:
  - "[[Reuse compilation results between commands]]"
---

# Keep the results of a program that has errors

A change of a signature in a file that many others use leaves errors in some of them. `fa check` then reads all the files that use it again after each correction, because a program with an error leaves [no record](../incremental-compilation.md#the-records-of-the-check): the record of a file goes with the code of its functions, and a refused program is never lowered.

An error in one body does not have this cost: the other files keep the records of the last program without error.

## Acceptance

- After a change of a signature in `foundation` with ten wrong callers, the correction of one of them only checks this file again, and the files that an error still reaches.
- The records of a refused program only serve the check. The lowering asks for the code of their functions when the program is right.
- `conformance edits` still finds the same diagnostics as a check of everything.
