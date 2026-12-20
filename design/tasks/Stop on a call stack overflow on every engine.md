---
status: done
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

## Result

Done on 2026-12-20. The interpreter stops at 20,000 open blocks and the JavaScript catches the `RangeError` of the host around its entry. `conformance/level-0/stops/stack-overflow.fa` runs on both engines. Standard error is now compared line by line, so the program also proves that no place follows.
