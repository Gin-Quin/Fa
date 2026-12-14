---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - runtime
---

# Refresh stale compressed link comments

**Stale comments on compressed links (found by `pending-implementation-notes`, 2026-12-06).**
`TreeArenas::compressed` and `compressed_any` (`packages/codegen-llvm/src/lower/trees.rs`) describe links as offsets from a runtime `fa_arena_base`, which doesn't exist: a link is the absolute address divided by 8 inside the band of `ARENA_SPACE_START`..`ARENA_SPACE_END` (`documentation/types/unions.md`, implementation section). The comment of `reserves_arena_space` (`src/runtime.rs`) says "with or without the C library", while `prepare_tree_arenas` allocates no region in a C library. Comment-only fix.

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)
