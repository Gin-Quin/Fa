---
status: done
priority: P2
milestone: beta
area: Compiler
tags: [compiler, incremental, driver, checker, native, performance, blood]
ids: []
depends-on:
  - "[[Reuse compilation results across edits]]"
---

# Reuse compilation results between commands

A command of the compiler started cold: `fa check` read all the bodies of the workspace again after the edit of one. The [compiler written in Fa](../../compiler/README.md) now keeps its [results in a cache](../incremental-compilation.md#between-commands), which the next commands, other work trees and a continuous integration share.

The Rust compiler keeps its [sessions](../driver.md#sessions) and gets no cache: it is the reference, and the first compiler of a [bootstrap](../../compiler/README.md#building-the-compiler-with-itself).

## Acceptance

1. **[x] Reuse native objects before generating LLVM IR.** The key of a unit comes from the Fa IR with everything that affects its object. An unchanged build writes no LLVM IR, and the edit of a private body writes one unit.
2. **[x] Know what an edit reaches.** A record for each file says what it promises and what it saw of the others. Changed from the first plan, which followed each definition: the bodies of one file are checked in about 20 ms, so following the functions inside a file would bring little and need a rule for each thing that a body can read.
3. **[x] Load the results on demand.** The records hold digests and summaries, and the code of a function is only read when something needs it.
4. **[x] Keep them between commands**, under [stable identities](../incremental-compilation.md#identity-across-edits). The place, the size limit and how to clear it are [documented](../../documentation/architecture/dependencies.md#cache).
5. **[x] Share the work between programs.** The packages of a workspace share the records of their common files, and their programs are compiled at the same time.

## Verification

- `conformance edits` compares both checks on random edits of each conformance program, and `just self edits` compares whole commands on [written edits](../../conformance/edits/) and on random ones.
- Missing, cut and damaged results are misses, and simultaneous commands can write the same one: see the [tests of the cache](../../compiler/packages/driver/library/cache.test.fa).
- The [measures](../incremental-compilation.md#cost) compare cold, unchanged and edited commands.

What could still save time is in the [design note](../incremental-compilation.md#decisions-of-the-compiler-in-fa). One case has its own note: [[Keep the results of a program that has errors]].
