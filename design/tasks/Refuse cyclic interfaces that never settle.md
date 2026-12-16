---
status: todo
priority: P2
milestone: alpha
area: Analyzer
tags: [analyzer, modules, recursion, checks, incremental]
---

# Refuse cyclic interfaces that never settle

A cyclic unit is analyzed in at most four rounds and its last interfaces are published, whether or not they still change.

[Module a](../reviews/repros/alpha-cycles/oscillate/library/a.fa) takes the static of [module b](../reviews/repros/alpha-cycles/oscillate/library/b.fa), which is 1 when the type of a's static is `String` and `"x"` otherwise. No value satisfies both. The interfaces alternate between two answers. On `a0bf80994` both package paths accept the [package](../reviews/repros/alpha-cycles/oscillate/) and Bun and native print 1. Expect the error of an [initializer cycle](../../documentation/architecture/modules.md#module-level-values-and-initialization).

In [this package](../reviews/repros/alpha-cycles/growing/) [a](../reviews/repros/alpha-cycles/growing/library/a.fa) returns a function that calls [b](../reviews/repros/alpha-cycles/growing/library/b.fa), which calls a. Each round adds a function layer to the return type. Both paths accept it. Expect `EFF020`, as for a [recursive function without a return type](../../documentation/functions/defining-functions.md#return-type-and-effects) in one file.

Never publish an interface that the last round changed. Give the documented error where one applies. For any other unit that still changes at the bound, reuse an existing diagnostic. A new code needs the owner's approval. The answer must not depend on the number of declarations, on unrelated declarations or on the path. Adding one unused function to `a.fa` must not change the result. Compare standalone files, both package paths and an edit against fresh analysis.
