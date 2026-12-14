---
status: todo
priority: P1
milestone: alpha
area: Unions
tags: [unions, generics, types, ownership]
---

# Check dependent union members after generic substitution

In [this generic instantiation](../reviews/repros/alpha-drops/array-tuple.fa), the two-task tuple and an array of tasks cannot be distinguished. The [concrete union](../reviews/repros/alpha-drops/array-tuple-direct.fa) gives `TY040` and the generic form passes at `1a904fba1`. The two representations would require opposite destruction orders.

Apply [the distinguishability rule](../../documentation/types/unions.md#members-must-be-distinguishable) after substituting and normalizing the complete union. Carry the requirement through local and imported wrappers, fields, inferred joins and callbacks. Do not treat constraints as stored unions. Preserve duplicate normalization, optionals, distinct fields, and the behavior of different written resources. Keep the existing diagnostics for unsupported joins and ambiguous stores.
