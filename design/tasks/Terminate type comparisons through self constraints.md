---
status: blocked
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

Use `type Predicate<A> = (x: A) => Boolean` and `function echo = <T: Predicate<Predicate<T>>>(x: T): Predicate<T> => x`. Compare with the unconstrained `<T>` declaration. Check the same function types written out, including an assignment in the body. At `13a1a2b7c` the constrained cases also stop the checker in standalone and both package modes. A parameter comparison can repeat after the direction of a function argument comparison reverses. Require a terminating comparison using the actual types on both sides, preserve valid conversions and keep unrelated recursive record checks working.

Use two and four nested predicates as bounds, with the target containing one more or one fewer predicate. Repeat with inline function types. For a ninth case use the bound `Predicate<Predicate<T>>` and the target `Predicate<T>?`. All nine checks fail to terminate on `13a1a2b7c`. Moving the optional inside the target as `Predicate<T?>` already gives `E-TYPE-1`. Keep equal depths valid. For `T: { child: T }`, assigning `x: T` to `{ child: { child: T } }` remains valid.

Test each branch independently. One unsuccessful comparison can recur within a branch of a union even when another branch succeeds. The result of that branch must not change later comparisons after the full relation succeeds. Compare cold, warm and reversed query orders. Keep the existing proof for a genuine recursive record and all its other required fields. Check literal adaptation, assignment, view and copy relations separately.

Measure a chain of 1,024 parameters, each bounded by the previous parameter, with the first bounded by `Integer`. Compare the first and repeated queries, small unrelated declarations and circular constraints. Avoid scanning every active comparison again at each bound.

Use the following two-field pattern and grow it by giving each additional field its own name and extra record.

```fa
type Predicate<A> = (x: A) => Boolean
type Choices<T> = { f0: Predicate<T> } | { f1: Predicate<T> }
type Bound<T> = {
    f0: Predicate<Choices<T> | { z0: Integer }>
    f1: Predicate<Choices<T> | { z1: Integer }>
}
function echo = <T: Bound<T>>(x: T): Choices<T> => x
```

With eight fields, the trial at `1e68edfc2` reaches only nine distinct comparisons of a bound but visits them 876,809 times, even on a repeated query. Optimized checking grows from about 165 ms for seven fields to 1.7 seconds for eight. Require `E-TYPE-1` on the return without enumerating the orders in which alternatives can be tried. Also test an independent matching field, earlier and later in the union, and a nonrecursive control. Reusing an unfinished failure must never rule out a valid alternative.
