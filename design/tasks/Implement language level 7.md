---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-7, collections, foreign, workers]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Implement language level 7

Add pools, relations, columnar collections, [foreign code](../../documentation/advanced/foreign-code.md), [workers, channels, locks and parallel iterations](../../documentation/advanced/concurrency.md#multithreading) and compile-time evaluation.

## When the level opens

Separate the work by domain. Record the ownership rules for values crossing a worker or foreign boundary and the inputs available to compile-time evaluation. Include [static inputs](../incremental-compilation.md#processing-a-revision) in dependency tracking and test a change to a file read at compile time with all Fa sources unchanged.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
