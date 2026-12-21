---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-0, interpreter, javascript, native]
ids: []
---

# Stop when memory runs out on every engine

## Result

A string doubled in a loop exhausted the host’s memory during review. The [interpreter](../intermediate-representation.md#33-stops) gained a 128 MiB memory budget and the [JavaScript entry](../javascript-output.md#31-module) catches the host’s `RangeError`. Both report `stop: out of memory` without a location and exit with status 101.

[Memory exhaustion program](../../conformance/level-0/stops/out-of-memory.fa) verified in `1d58d7c25`. The interpreter also passed under a 512 MB address space limit. Repeat with the [native allocator](Implement%20language%20level%204.md) at level 4.
