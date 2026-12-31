---
status: backlog
priority: P2
milestone: beta
area: Library
tags: [library, arrays]
ids: []
depends-on: []
---

# Append a list to another one

No method adds all the items of a list at the end of another one:

```fa
mutable items = [1, 2]
items.push(...[3, 4]) -- error: FN029
```

`push` takes one item, `[...items, ...others]` builds a third list, and a loop asks for the capacity again at each step. The compiler written in Fa has its own function `append` and calls it 105 times.

## Proposal

`items.append(others)` for `Array`, `GrowingArray` and `Pool`. It reserves the room once, then adds the items in their order. It copies structures, like `[...others]`, and moves them when `others` is at its last use.

An array given to its own `append` is a case to define: `items.append(items)` doubles the list, or is refused like the other [arguments that alias](../../documentation/advanced/reference-checking.md#arguments-that-alias).

## Acceptance

- One allocation at most for a call, on every engine that allocates.
- The items of a list at its last use move: the program works with resources.
- `append` of the compiler in Fa (`compiler/packages/foundation`) disappears.
