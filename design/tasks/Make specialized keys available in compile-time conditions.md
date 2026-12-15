---
status: todo
priority: P2
milestone: alpha
area: Analyzer
depends-on: ["[[Schedule key specializations only for active applications]]"]
tags: [analyzer, generics, comptime, checks]
---

# Make specialized keys available in compile-time conditions

In [a key-dependent condition](../reviews/repros/alpha-keys/guard.fa), `@if key == "x"` should select only the first of two [compile-time paths](../../documentation/types/fields.md#key-sets-as-compile-time-parameters). At `1a904fba1` the standalone checker reports `TF011` with `META001`, saying the key is unknown. Expect 1 on each engine. Check different key orders, nested paths and discarded arms, including target-restricted work that is selected only for some keys.
