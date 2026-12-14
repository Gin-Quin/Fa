---
status: backlog
priority: Non classée
area: Iteration
tags:
  - strings
  - interpreter
  - codegen
  - iteration
ids:
- E6
---

# Preserve compile-time writes through Bytes iteration

**Writes through the iteration variable of `Bytes` are lost at compile time.**
`mutable bytes = Bytes.from([1, 2, 3])`, `for item in bytes { item = 9 }`, then `bytes.get(0) ?? 0` prints `9` on Bun, Node, web and the LLVM targets, `1` in an `@` call (the same loop over an `Array<Integer>` gives `9` everywhere): `reviews/repros/moves-soundness-corpus/bytes-iteration-write.fa`. The value-semantics table writes `Bytes` by index (`writeBytes`) meanwhile. Acceptance: the repro as a case with `-- prints:`.

[3. Completeness](../todo.md#3.%20Completeness)
