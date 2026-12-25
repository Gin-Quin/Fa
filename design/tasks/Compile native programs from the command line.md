---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, cli]
ids: []
---

# Compile native programs from the command line

Accept `--target=native` in `fa run`, `fa build` and `fa test`. Print the generated text with `fa compiler llvm <file>`.

Run every accepted Fa program of the [conformance folders](../../conformance/README.md) natively from the driver tests. A program can announce a different result for the [bounds of the target](../../documentation/values/numbers.md#compatibility-with-javascript).
