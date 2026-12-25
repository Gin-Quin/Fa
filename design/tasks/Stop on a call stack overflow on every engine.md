---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-0, interpreter, javascript, tests]
ids: []
---

# Stop on a call stack overflow on every engine

## Result

Both engines report `stop: stack overflow` on a single line without a source location and exit with status 101. The [interpreter limit](../intermediate-representation.md#33-stops) is 20,000 open blocks. The [JavaScript entry](../javascript-output.md#31-module) catches the host’s `RangeError`.

[Stack overflow program](../../conformance/level-0/stops/stack-overflow.fa) verified in `1d58d7c25`. The [native engine](../native-code.md#6-stops-and-limits) prints the same line, with a stack of 1 MiB and of 8 MiB. An optimized build can turn a recursion into a loop, which has no limit.
