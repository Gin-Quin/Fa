---
status: backlog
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

## To decide

- **Compute in the expected type.** The result of the lambda is an `Integer`: `a - b` converts its operands first. The rule would be the same for `let gap: Integer = a - b`.
- **Refuse it**, with the comparison to write in the message.

The first one gives what the reader expects, but it makes the type of an operation depend on what receives it. Compare with what a literal does today.

## Acceptance

- The program above prints `[1, 2, 3]`, or does not compile.
