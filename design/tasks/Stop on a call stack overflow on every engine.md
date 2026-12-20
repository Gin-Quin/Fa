---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, interpreter, javascript, tests]
---

# Stop on a call stack overflow on every engine

The documentation says that a program [stops](../../documentation/values/errors.md#stops) when the call stack overflows, with the status 101.

Decided by Fable on 2026-12-20, in the [intermediate representation](../intermediate-representation.md#33-stops): one line, `stop: stack overflow`, without a place.

- Interpreter: the message loses its place and takes the decided text.
- JavaScript: the [entry catches the `RangeError` of the host](../javascript-output.md#31-module) when the program holds a cycle of calls.
- Admit `conformance/legacy/programs/stack-overflow.fa` at level 0, run by both engines.
