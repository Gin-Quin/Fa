---
status: done
priority: P2
milestone: alpha
area: JavaScript
depends-on: ["[[Implement language level 1]]"]
tags: [javascript, codegen, levels]
---

# Write integers narrower than Int53 in JavaScript

Slice 1 of [level 1](Implement%20language%20level%201.md). The JavaScript generator refuses every integer type but `Int53`, because its helpers only know the safe integers.

Accept every integer type whose range is inside `Int53`. An operation with `or stop` checks the range of the local that receives it and stops with the exact result and the type name, as the [IR says](../intermediate-representation.md#25-values). The output of a program that only uses `Int53` does not change. The nine IR programs of `packages/interpreter/tests/programs/` with sized types become shared programs that both engines run.

## Result

The generator accepts every integer type inside `Int53`. A helper has two forms, written only when a program uses them: the one of `Int53`, unchanged, and one that takes the bounds and the name of a narrower type ([section 3.4](../javascript-output.md#34-checks-and-stops)). The shared IR programs with sized types run on Bun in both styles.

A review by another model found six points of low weight, all applied: one helper text per form, the bound of `Int53` in one function, and the body of a `catch` through the depth counter.
