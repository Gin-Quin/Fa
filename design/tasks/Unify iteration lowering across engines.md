---
status: backlog
priority: Non classée
milestone: alpha
area: Iteration
tags:
  - codegen
  - collections
  - iteration
  - strings
  - interpreter
ids:
- E6
- '23'
---

# Unify iteration lowering across engines

Represent iteration kinds with one form in `lower/iteration.rs`. Adopt it first at compile time for writes through the iteration variable of `Bytes`, then on JavaScript and LLVM.

**Writes through the iteration variable of `Bytes` are lost at compile time.**
`mutable bytes = Bytes.from([1, 2, 3])`, `for item in bytes { item = 9 }`, then `bytes.get(0) ?? 0` prints `9` on Bun, Node, web and the LLVM targets, `1` in an `@` call (the same loop over an `Array<Integer>` gives `9` everywhere): [iteration example](../reviews/repros/moves-soundness-corpus/bytes-iteration-write.fa). The value-semantics table writes `Bytes` by index (`writeBytes`) meanwhile. Acceptance: the repro as a case with `-- prints:`.
