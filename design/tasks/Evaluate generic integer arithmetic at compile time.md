---
status: blocked
priority: P1
milestone: alpha
area: Arithmetic
tags: [arithmetic, comptime, generics, numbers, native, javascript]
depends-on: ["[[Check generic integer arithmetic at its actual destination]]"]
---

# Evaluate generic integer arithmetic at compile time

```fa
function echo = <T: Integer>(x: T): T => x + x
function calc = (): Int8 => {
    let left: Int8 = 100
    echo<Int8>(left)
}
static result = @calc()
export function = () => { console.log(result) }
```

At `13a1a2b7c` both analysis paths build the program for Bun and native and print 200. With a concrete `Int8` parameter and result, both builds give `META013` at `@calc()`. Require that diagnostic in the generic case, including ordinary release builds. With input 60 require 120. With input 100 and an `Int64` destination for the sum require 200. The ordinary [widening issue](Widen%20arithmetic%20at%20compile%20time.md) affects the concrete version of that control.

Use the actual generic arguments for [compile-time evaluation](../../documentation/advanced/metaprogramming.md). With `Int64` input and result, doubling 2⁶² prints 9223372036854776000 on both targets. Require `META013`. Repeat with 2⁵² and require 2⁵³. With `Integer` input and result, require `META013` for the latter operation on Bun and 2⁵³ on native. Compare explicit and inferred arguments, a forwarded call, exact values above 2⁵³ on wide types and [target changes](Track%20target%20bounds%20in%20compile-time%20arithmetic.md).
