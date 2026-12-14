---
status: todo
priority: P2
milestone: alpha
area: Analyzer
tags: [analyzer, generics, iteration, diagnostics]
---

# Resolve iteration bindings once in specialized key loops

[An ordinary loop](../reviews/repros/alpha-keys/iteration.fa) inside a key loop gives `TF011` with `E-DECL-2` at the only declaration of `number` in both check pipelines at `1a904fba1`. Replacing `for` with `for parallel` gives the same self-conflict on native. Both work outside a key loop.

Resolve bindings independently for each [key specialization](../../documentation/types/fields.md#implementation-details). Preserve detection of genuine duplicate declarations. Check captured iterations, several keys and both ordinary and parallel iteration. The ordinary example should print 1, 1 and 2.
