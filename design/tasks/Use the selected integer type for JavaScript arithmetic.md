---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, arithmetic, generics, numbers]
depends-on: ["[[Check generic integer arithmetic at its actual destination]]", "[[Represent integer literals at their generic width on JavaScript]]", "[[Convert generic integer results to their JavaScript representation]]"]
---

# Use the selected integer type for JavaScript arithmetic

```fa
function increment = <T: Integer>(x: T): T => x + 1
export function = () => {
    let input: Int64 = 21
    console.log(increment<Int64>(input))
}
```

At `13a1a2b7c` both package analysis paths accept the program. Bun, Node and the web bundle stop inside `increment` when adding a number to a bigint. Both native levels print 22. Inferring the argument type makes no difference. With the same input, `x` prints 21 and `x + x` prints 42. The [refusal for an Int64 constraint](Support%20arithmetic%20on%20Int64-constrained%20parameters%20on%20JavaScript.md) has a different starting point. Here the constraint is `Integer`.

Use the selected [operand and result types](../../documentation/values/numbers.md#result-types) even when several widths satisfy the constraint. In the [doubling case](Check%20generic%20integer%20arithmetic%20at%20its%20actual%20destination.md), JavaScript prints 200 for `Int8` in both modes. Require exit 101 with checks and −56 without. An `Int64` result must give 200 in the proper representation. Test that result against a typed peer.

Double 2⁶² at `Int64`. JavaScript gives positive 2⁶³. Require a checked stop or −2⁶³ in an unchecked build. Double 2⁵² at `Integer` with checks on and require a stop before conversion to `Int64`. The same operation starting at `Int64` must produce 2⁵³. Cover both widths in the same program, forwarding through a second generic function and mixed integer and float constraints.
