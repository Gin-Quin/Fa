---
status: blocked
priority: P1
milestone: alpha
area: Arithmetic
tags: [arithmetic, generics, types, native, checks]
depends-on: ["[[Check integer ranges on generic values]]"]
---

# Check generic integer arithmetic at its actual destination

```fa
function twice = <T: Integer>(x: T): T => x + x
export function = () => {
    let input: Int8 = 100
    console.log(twice<Int8>(input))
}
```

Build with `--overflow-checks=true`. At `13a1a2b7c` native O0 and O3 print −56. The same program with a concrete `Int8` parameter and result stops with exit 101. Require that [overflow](../../documentation/values/numbers.md#overflow) stop for the generic function too. With checking off require −56. Return `Int64` instead and require 200 in either mode. The same function applied to 60 must give 120 in both result types. Test inferred and explicit type arguments.

Double 4,611,686,018,427,387,904 with an `Int64` argument and return either `T` or `Int64`. Both native levels stop with exit 101 when checking is on, but the generic error names `Integer`. Require the overflow report to name `Int64` as in the concrete version and point to the addition. With checking off require −9,223,372,036,854,775,808.

Keep the range of a stored value distinct from the range computed by an operation on it. Check intermediate steps in their computation type and the final result in its selected destination. In `x + 1` the literal contributes its value. With an `Int8` result, a parameter constrained to `Int8` or to `Integer<min = -10, max = 10>` currently gets `E-NUM-14` even though the plain equivalents pass. Check 126 and 127 and keep the range proof for the narrower bound.

Include a ranged argument with wide storage, a compound assignment, an average whose intermediate exceeds the destination, and an operation that overflows before cancellation. Verify that [JavaScript](Use%20the%20selected%20integer%20type%20for%20JavaScript%20arithmetic.md) and [compile-time evaluation](Evaluate%20generic%20integer%20arithmetic%20at%20compile%20time.md) can consume the same information before admitting new expressions.
