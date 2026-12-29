---
status: backlog
priority: P3
milestone: beta
area: Checker
tags: [checker, level-3, memory]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Copy a slice whose items are structures

```fa
mutable rows: Array<Array<Integer>> = [[], [1]]
let last = copy rows[1..] -- error: MEM004, which says to write `copy rows`
```

A slice read as a value is a new array. The compiler builds it before the copy, so it takes the items from `rows` when they are structures. With numbers or strings, the same line works. A name for the slice works too:

```fa
use part = rows[1..]
let last = copy part
```

The operand of `copy` should be read as `use` reads it, as a view of the array, and only its items copied. This also saves the array that `copy numbers[1..]` builds twice today.
