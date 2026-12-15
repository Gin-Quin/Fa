---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, generics, modules, checks]
depends-on: ["[[Retain generic owner parameters in imported copy checks]]", "[[Propagate generic copy checks through import cycles]]"]
---

# Distinguish implicit stores from explicit copies in published requirements

Import a generic identity and forward it through a second export. Change `=> copy item` to `=> item`. Both versions reject a task with `MEM003`. Only the latter stores the borrowed argument implicitly. Their interfaces and the forwarded requirements must differ, including on edit and undo. If both stores occur, preserve the implicit witness even if an explicit copy came first.

Publish both requirements after move analysis. A proven move, a fresh value and a shared handle need no implicit copy. Keep the existing diagnostics while the [whole-binding migration](Migrate%20fixtures%20and%20benchmarks%20to%20explicit%20copies.md) proceeds.
