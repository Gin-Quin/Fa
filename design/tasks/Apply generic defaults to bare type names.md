---
status: blocked
priority: P1
milestone: alpha
area: Generics
tags: [generics, types, parameters, ownership, modules]
depends-on: ["[[Bind generic defaults to the selected earlier arguments]]", "[[Preserve method owners in default type arguments]]"]
---

# Apply generic defaults to bare type names

[Name a generic record in a parameter type](../reviews/repros/alpha-callable/bare/application/main.fa) without braces or explicit arguments. Both checker paths at `8cf0cddbc` miss the `MEM003` required by the [copy condition](../../documentation/types/generics.md#copy-conditions) on the defaulted task. [An imported type](../reviews/repros/alpha-callable/required/application/main.fa) with a [required parameter](../reviews/repros/alpha-callable/required/library/Dummy.fa) also passes. The local form correctly reports `TY003`.

Apply the declaration's arguments at each type use, including signatures, aliases, optional and nested annotations and unused declarations. Distinguish a namespace prefix and a construction still awaiting field inference. Do not apply a written specialization a second time. Check a defaulted integer, anonymous literals using their annotation and an explicit override.
