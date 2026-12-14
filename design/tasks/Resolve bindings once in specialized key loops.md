---
status: todo
priority: P2
milestone: alpha
area: Analyzer
tags: [analyzer, generics, iteration, diagnostics]
---

# Resolve bindings once in specialized key loops

[An ordinary loop](../reviews/repros/alpha-keys/iteration.fa) inside a key loop gives `TF011` with `E-DECL-2` at the only declaration of `number` in both check pipelines at `1a904fba1`. Replacing `for` with `for parallel` gives the same self-conflict on native. Both work outside a key loop.

Resolve bindings independently for each [key specialization](../../documentation/types/fields.md#implementation-details). Preserve detection of genuine duplicate declarations. Check captured iterations, several keys and both ordinary and parallel iteration. The ordinary example should print 1, 1 and 2.

On the same base [range iteration](../reviews/repros/alpha-keys/range.fa), [while let](../reviews/repros/alpha-keys/while.fa), [a pattern](../reviews/repros/alpha-keys/when.fa) and [tuple destructuring](../reviews/repros/alpha-keys/destructure.fa) all conflict with their own bindings. A single [reference alias](../reviews/repros/alpha-keys/use.fa) gives `REF003` for redeclaring a live alias. The direct controls all pass. Preserve genuine redeclaration and alias conflicts. For each instance print the key's value 1 first, then 0 and 1 for the range, 4 and 5 for the tuple and 1 for each of the others.
