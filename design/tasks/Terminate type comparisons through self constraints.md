---
status: todo
priority: P1
milestone: alpha
area: Types
tags: [types, generics, constraints, checks, tests]
---

# Terminate type comparisons through self constraints

Check these declarations separately.

```fa
function echo = <T: T>(x: T): Integer => x
function echo = <T: T>(_x: T): T => 42
```

At `a5756760d` the standalone checker and both package analysis paths terminate with a stack overflow in each case. With `<T>` all six checks give `E-TYPE-1`. Require that diagnostic in each direction with the self constraint too. Returning `x` as `T` is valid. With `<T: Integer>` both original declarations check cleanly.

A [generic body](../../documentation/types/generics.md#constraints) may rely only on what the constraint guarantees. A condition that every argument satisfies gives no evidence that the argument is an integer or accepts every integer. Keep reflexivity, genuine recursive record comparisons and the [recursive constraint on the next field](Reuse%20unchanged%20generic%20parameters%20on%20reanalysis.md) working. Check both directions, repeated comparisons and aliases. Keep circular defaults separate.
