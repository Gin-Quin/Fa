---
status: done
priority: P2
milestone: beta
area: Compiler
tags: [native, performance, compiler]
ids: []
depends-on: ["[[Generate native units independently]]"]
---

# Optimize native programs in several units

**Completed on 27 December 2026** · [Verification](../journal.md#optimized-builds-on-every-core) · [Design](../native-code.md#8-units)

`fa build --target=native` gave LLVM a single unit, so one core optimized the whole program. It now has one unit for each file, and the ThinLTO of LLVM copies small functions between them.

## Acceptance

1. An optimized build uses every core and takes less time than Rust on the [large comparison projects](../journal.md#optimized-builds-on-every-core).
2. Of six programs of several files, five run as fast as with one unit, and one takes 5 % longer.
3. The same sources give the same executable on 2 and on 8 threads.

A program of one file still has one unit. Splitting a file would need units smaller than what an edit recompiles.
