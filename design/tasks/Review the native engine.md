---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, tests]
ids: []
depends-on:
  - "[[Generate native units independently]]"
  - "[[Compile native programs from the command line]]"
---

# Review the native engine

## Result

| Check | Result |
| --- | --- |
| Programs | Every IR program and every accepted Fa program prints what it announces, without and with optimization. Every IR program that ends normally leaves no block of memory. |
| Generated programs | 22,499 accepted programs of the [level 3 generators](../journal.md#level-3-complete) give the same output and status on the interpreter and in native code. They cover references and effects, resources and destruction, and map entries. 3,204 random IR programs also agree on the interpreter, on JavaScript and in native code. Other generators compared numbers, strings, arrays and tables. |
| [Legacy corpus](../../conformance/README.md#admitting-a-legacy-program) | 1,320 of the 5,014 files compile for the native target, and 1,314 give the same result as the interpreter. The other 6 exceed the time, stack or memory limit of the interpreter. |
| Limits | The [stack](Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) programs stop as on the other engines, under several sizes of stack and of address space. A [recursive value](../../conformance/level-3/recursive/deep.fa) of 50,000 levels needs no more than 1 MiB of stack. |
| Reading | The generator, the runtime and the shared algorithms were read completely, then reviewed again by a second reader who had not written them. |

The [journal](../journal.md#level-4-complete) lists the defects that these checks found. Each one has a program that fails without its correction.
