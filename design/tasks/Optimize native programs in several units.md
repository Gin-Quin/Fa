---
status: backlog
priority: Non classée
milestone: beta
area: Compiler
tags: [native, performance, compiler]
ids: []
depends-on: ["[[Generate native units independently]]"]
---

# Optimize native programs in several units

`fa build --target=native` gives LLVM [a single unit](../native-code.md#8-units), so one core optimizes the whole program. It is the only stage of a clean build that does not use every core.

On 27 December 2026, 159,000 lines of ordinary code take 41 s, where Rust takes 31 s with its 16 units. With a single unit, Rust takes 78 s.

## Acceptance

- An optimized build uses every core and takes less time than Rust on the [comparison projects](../journal.md#generic-code-and-aliases).
- A program runs as fast as with one unit, or the note records what it loses. LLVM sees no call from one unit to another, so small functions may need a copy in each unit that calls them.
- The same sources give the same executable on any number of cores.
