---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-7, collections]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Read collections with iterators

**Completed on 29 December 2026** · [Language](../../documentation/control-flow/loops.md#element-by-element-with-values) · [Checker](../checker.md#iterators)

`values()` and `keys()` read a collection element by element, through `map`, `filter` and `firstValues`, up to `toArray()`, `reduce`, `find`, `some`, `every` or a `for`. The checker writes one loop, so no engine changed.

An iterator [is not a value](../decisions.md#an-iterator-ends-where-it-is-written). Before this change, `keys()` and `values()` of a map and `values()` of a set gave arrays: write `users.keys().toArray()` for the former result.

The [conformance programs](../../conformance/level-7/iterators/) cover the order of the callbacks, the changes, the errors and the destruction of the elements. 10,500 random chains give the output of a model on the three engines.
