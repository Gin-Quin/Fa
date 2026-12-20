---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, interpreter, javascript, tests]
---

# Stop on a call stack overflow on every engine

The documentation says that a program [stops](../../documentation/values/errors.md#stops) when the call stack overflows. It gives the exit status, 101, and not the text of the reason.

- The interpreter has a provisional limit on the depth of the calls, with its own message.
- The JavaScript output does nothing: the engine throws a `RangeError`, and the program exits with another status.

Decide the reason text and where it is detected in JavaScript, write it in the [intermediate representation](../intermediate-representation.md#33-stops) and in the [JavaScript output](../javascript-output.md), then admit `conformance/legacy/programs/stack-overflow.fa` at level 0.
