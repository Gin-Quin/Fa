---
status: todo
priority: P2
milestone: alpha
area: JavaScript
depends-on: ["[[Implement language level 1]]"]
tags: [javascript, codegen, levels]
---

# Write integers narrower than Int53 in JavaScript

Slice 1 of [level 1](Implement%20language%20level%201.md). The JavaScript generator refuses every integer type but `Int53`, because its helpers only know the safe integers.

Accept every integer type whose range is inside `Int53`. An operation with `or stop` checks the range of the local that receives it and stops with the exact result and the type name, as the [IR says](../intermediate-representation.md#25-values). The output of a program that only uses `Int53` does not change. The nine IR programs of `packages/interpreter/tests/programs/` with sized types become shared programs that both engines run.
