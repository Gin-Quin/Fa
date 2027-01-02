---
status: todo
priority: P2
milestone: beta
area: Library
tags: [library, arrays]
ids: []
depends-on: []
---

# Push several items and lists at once

`push` took one item, `[...items, ...others]` builds a third list, and a loop asks for the capacity again at each step. The compiler written in Fa had its own function `append` and called it 105 times.

The owner decided on 2027-01-02: no new method. `push`, and the `add` of pools, take several items and collections by the [rules of a variadic parameter](../../documentation/functions/defining-functions.md#variadic-parameters), as in JavaScript.

```fa
let others = [3, 4]
mutable items = [1, 2]
items.push(...others, 5, ...others)
```

## Acceptance

- [ ] One allocation at most for a call, on every engine that allocates.
- [ ] The items of a list at its last use move: [the program](../../conformance/level-3/destroy/push-several.foreign.fa) works with resources.
- [ ] `append` of the compiler in Fa (`compiler/packages/foundation`) disappears.
