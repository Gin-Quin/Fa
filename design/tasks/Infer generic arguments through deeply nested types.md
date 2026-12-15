---
status: todo
priority: P1
milestone: alpha
area: Generics
tags: [generics, types, inference, checks]
---

# Infer generic arguments through deeply nested types

[Infer a record parameter below 32 arrays](../reviews/repros/alpha-callable/depth/application/main.fa). At `8cf0cddbc` both checks give `E-TYPE-1`. The same construction at depth three passes. At depths 32 and 34 giving the parameter explicitly works. The inferred form also needs to print 0.

Follow [inference evidence](../../documentation/types/generics.md#inference) through nested types without discarding a candidate because of depth. Check ordinary functions, record constructors, recursion, shared subtypes and a genuine mismatch. Keep distinct binders separate. A missing candidate due to incomplete traversal cannot justify applying a default.
