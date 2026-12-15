---
status: todo
priority: P1
milestone: alpha
area: Generics
tags: [generics, types, methods, modules, incremental]
---

# Preserve method owners in default type arguments

[Omit a method-constrained type argument](../reviews/repros/alpha-callable/method/application/main.fa) whose [default names a private type](../reviews/repros/alpha-callable/method/library/Dummy.fa). Both checker paths at `8cf0cddbc` give `GN018` even though the default specifies the declaration with the required method. The local form has the same failure. Writing both arguments explicitly in that file works.

Resolve the [method requirement](../../documentation/types/generics.md#constraints) from the declaration supplying the argument. Keep substitutions of earlier parameters and explicitly supplied arguments distinct. Change the default to a different owner with the same fields, check its methods and repeat after undo. Cover imported signatures and a fresh analysis beside a reused report.
