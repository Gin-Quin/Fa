---
status: done
priority: P1
milestone: alpha
area: Types
tags: [types, references, effects, loops]
---

# Close loop reference origins before accepting writes

[Forward a reference through 21 bindings](../reviews/repros/alpha-projections/loop-chain.fa). Both checkers at `8cf0cddbc` miss `EFF007` on the call. With two bindings they report it. The immutable reference eventually reaches the call in both programs. Iterating over existing places to stability now refuses the long chain with `EFF007` too.

Include all reachable origins from entry, back edges and continuations before accepting a write. Preserve the order of definite replacements, dead paths and exits. Check short and long chains, both directions, cycles, nested loops and increasing path depth. A wholly mutable chain must end in `12 true`. Length alone cannot establish convergence.

[Summarize growing reference origins at loop heads](Summarize%20growing%20reference%20origins%20at%20loop%20heads.md) covers loops that create new places on successive walks.
