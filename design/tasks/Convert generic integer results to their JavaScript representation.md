---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, generics, numbers, types, tests]
depends-on: ["[[Check integer ranges on generic values]]"]
---

# Convert generic integer results to their JavaScript representation

Run this application with and without the explicit type argument.

```fa
function echo = <T: Integer>(x: T): Int64 => x
export function = () => {
    let input: Int8 = 41
    let result = echo<Int8>(input)
    console.log(result + 1)
}
```

On `13a1a2b7c` both package analysis paths accept the program. Bun, Node and the web bundle stop at the addition in the caller, which receives a number where it expects a bigint. Both native levels print 42. A concrete `Integer` parameter with the same result works. Reverse the conversion with `Int64<min = 1, max = 99>` as the input and type argument and `Integer` as the result. The caller now receives a bigint where it expects a number.

Use the actual source representation and the selected destination for each [implicit conversion](../../documentation/types/type-conversion.md#numbers). Verify both calls together, calling with the bound as the explicit type argument, and `T` to `T` identity. Preserve the JavaScript limits of `Integer` and the full range of `Int64`. Include arguments, bindings, returns and forwarding. Check against a typed peer and evaluate the source once. The callee returns a parameter directly. [Generic integer literals](Represent%20integer%20literals%20at%20their%20generic%20width%20on%20JavaScript.md) have a separate case.
