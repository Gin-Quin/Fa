---
status: todo
priority: P1
milestone: alpha
area: Generics
tags: [generics, types, inference, constraints, ownership]
---

# Bind generic defaults to the selected earlier arguments

[Apply a constrained record parameter and omit the next parameter](../reviews/repros/alpha-callable/prefix/application/main.fa). At `8cf0cddbc` both checker paths give `MEM003` for `Dummy<Rich>`. The argument satisfies just the record arm of the [union constraint](../../documentation/types/generics.md#constraints). The default `T = A` therefore denotes that arm. As with `Dummy<Rich, Plain>`, construction must pass and print 1. Explicit `Dummy<Rich, Rich>` still requires `MEM003`.

Complete each parameter against the preceding bindings before using it in a default or a later constraint. Check imports, numeric bounds, derived arguments and enclosing type parameters. [A default referring to itself](../reviews/repros/alpha-callable/cycle/application/main.fa) currently passes. Refuse unresolved circular defaults at the declaration, including `T = Array<T>`. Preserve legal recursive types.
