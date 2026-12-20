---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, interpreter, javascript, native]
---

# Stop when memory runs out on every engine

The [documentation](../../documentation/values/errors.md#stops) says that a program that runs out of memory stops, with the status 101. A program of level 0 reaches it by doubling a string in a loop.

On 2026-12-20 a generated program did exactly that (`u += u` 27 times in three nested loops, then `console.log(u)`): the interpreter asked for tens of gigabytes and the kernel killed the session of the lead, twice.

Decided by Fable on 2026-12-20, in the [intermediate representation](../intermediate-representation.md#33-stops): one line, `stop: out of memory`, without a place.

- Interpreter: a meter of the live strings and of the locals of the open calls, with a limit of 128 MiB, checked before each allocation. The same meter will count the heap values of level 1.
- JavaScript: the [entry catches the `RangeError` of the host](../javascript-output.md#31-module) when the program builds strings and repeats.
- A conformance program at level 0 that doubles a string without end, run by both engines.
- Native: at level 4, with the allocator of that engine.

## Result

Done on 2026-12-20 for the interpreter and the JavaScript. `conformance/level-0/stops/out-of-memory.fa` runs on both engines. The interpreter was run under a cap of 512 MB of address space: every stop is its own, never an abort of the system.

The native engine gets its own task with level 4.
