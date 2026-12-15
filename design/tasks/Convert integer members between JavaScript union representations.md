---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, unions, types, numbers, tests]
---

# Convert integer members between JavaScript union representations

[Convert an Integer or String to an Int64 or String](../reviews/repros/alpha-integer-storage/js-to-long-union.fa). The two integer types have [different JavaScript representations](../../documentation/types/type-conversion.md#numbers). The numeric result must test as `Int64`, compare equal to a typed peer and print `-9`. On `0d4542476`, Bun and Node print only `false false`.

The [opposite direction through a function](../reviews/repros/alpha-integer-storage/js-to-integer-function.fa) also requires `true true` then `-9`. [Widening UInt8 to UInt64](../reviews/repros/alpha-integer-storage/js-to-unsigned-union.fa) requires `true true` then `255`. Both JavaScript engines again give only `false false`. Both paths of package analysis accept all three. Native O0 and O3 show the same outputs under [native union widening](Update%20native%20tags%20when%20widening%20union%20storage.md).

Convert only the selected alternative when storing the value or passing it through a call. Preserve a shared String alternative, the original source and already matching types. Passing a plain integer in place of the source union already works. Check type tests and equality with a typed value separately from [literal comparisons](Compare%20optional%20wide%20integers%20on%20JavaScript.md).
