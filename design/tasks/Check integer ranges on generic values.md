---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, generics, numbers, checks, tests]
---

# Check integer ranges on generic values

Check this [generic function](../../documentation/types/generics.md#constraints) and call in an application entry.

```fa
function echo = <T: Integer>(x: T): Int8 => x
export function = () => {
    let input: Integer = 300
    console.log(echo<Integer>(input))
}
```

On `13a1a2b7c` both package analysis paths accept the program. Bun, Node and web builds print 300. Native O0 and O3 print 44. Inferring the argument type gives the same results. Without the call, the standalone and package checkers accept the function too. Replace the parameter type with `Integer` and remove the generic declaration. The checker gives `E-NUM-14` on the returned `x`.

Require that diagnostic in the generic body too. The full range of the bound can reach this return. An implicit [integer conversion](../../documentation/values/numbers.md) requires proof that each value fits. Try `Int16` to `Int8` with 130, `UInt16` to `Int8` with 260 and both `Integer` and `Int8` to `UInt8` with −1. All four are accepted on the same revision. Preserve a same-width identity, widening from `Int8` to `Int16` and `UInt8` to `UInt16`, and the ordinary type error for an unrelated type.

Cover assignment, argument passing, returns, aliases, indirect constraints, range tests, explicit conversion and a caller whose argument happens to fit. Keep arithmetic checks and required representation changes on the successful paths. Compare diagnostics after changing a bound and undoing the edit.
