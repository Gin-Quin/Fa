---
status: blocked
priority: P2
milestone: alpha
area: Arithmetic
tags: [arithmetic, generics, numbers, checks]
depends-on: ["[[Use the selected integer type for JavaScript arithmetic]]", "[[Evaluate generic integer arithmetic at compile time]]"]
---

# Accept negation of integer parameters

Check `function echo = <T: Integer>(x: T): T => -x` in an application and call it on 21 at `Int8`, `Integer` and `Int64`. On `13a1a2b7c` both analysis paths report `E-NUM-18` on `-x` with an inferred or explicit argument. The same refusal occurs with an `Int64` constraint. The concrete functions give −21 on Bun, Node, web and native.

The [prefix operator](../../documentation/values/numbers.md#result-types) preserves its operand's type. Require −21 in each case. Test the minimum signed value with checks on and off, a wider result that can hold the negation, and a constraint admitting a nonnumeric type. Keep the error for that last case.
