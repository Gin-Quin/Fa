---
status: done
priority: P3
milestone: beta
area: Language
tags: [checker, integers, collections]
ids: []
depends-on: []
---

# Order unsigned numbers by their difference

The usual comparator stops the program when the items have an unsigned type:

```fa
let items: Array<UInt32> = [3, 1, 2]
console.log(items.sort((a, b) => a - b)) -- integer overflow: -1 doesn't fit in UInt32
```

The difference of two `UInt32` is a `UInt32`, although the comparator must give an `Integer`. Every JavaScript developer writes this line, and nothing warns before the program runs. The compiler in Fa writes `Integer(a) - Integer(b)`, or a function `byNumber`.

## What was done

Nothing had to be decided: [the result of an operation is checked against the type it goes to](../../documentation/values/numbers.md#ranges-through-arithmetic). Every lambda with an expected result type already followed this rule: a stored function type, a parameter, a written result, the accumulator of `reduce`. `sort` and `sortInPlace` had no type to give, because their comparator may return any number. The checker then inferred the result of the lambda like that of `map`, in the type of the items.

The receiver of a function now says [what it does with a result that has no type](../../packages/checker/src/callbacks.rs). A comparator gives a number of which only the sign is read, so its arithmetic is exact like that of an operand of `<`, in each branch of an `if` or a `when` too. A function whose result is kept, like the one of `map`, still gives the type of its operands.

An item of type `UInt128` keeps the limit of every intermediate result: no wider type holds its negative difference, as in `a - b < 0`.

## Acceptance

- [x] The program above prints [`[1, 2, 3]`](../../conformance/level-2/comparator-differences.fa).
- [x] The compiler in Fa writes the plain difference.
