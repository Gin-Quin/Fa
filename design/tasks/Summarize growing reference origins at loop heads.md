---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, references, loops, checks]
---

# Summarize growing reference origins at loop heads

[Close loop reference origins before accepting writes](Close%20loop%20reference%20origins%20before%20accepting%20writes.md) covers forwarding between existing places. Some loops introduce a new place on every walk. The first two examples check at `a0bf80994`. With the early exit removed, each reaches 18 possible places for `current` after round 17 and 33 after round 32.

- [Fresh pool elements](../reviews/repros/alpha-projections/loop-fresh.fa) get a new identity on each call to `add`. The freshness clock advances from 17 to 18 and from 32 to 33 on those rounds.
- [Recursive fields](../reviews/repros/alpha-projections/loop-deeper.fa) extend the path through `next` each time. The freshness clock stays at zero.
- [Wrapping a record containing a closure](../reviews/repros/alpha-projections/loop-closure.fa) lengthens the relative path to the closure. Its maximum depth grows from 17 to 18 and from 32 to 33 while the number of interned places stays at one and the clock at zero.

The checker leaves with a head that the next walk can still change. There is no proof that the places already seen cover later writes, invalidations or aliases. Summarize recurring origins conservatively and verify that another walk adds nothing before accepting. Keep distinct fresh elements distinguishable where proved and preserve the order of definite replacements.
