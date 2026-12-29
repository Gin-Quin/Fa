---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [collections, compiler, formatter]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Build the items of a list with if and for

Let [an `if` without an `else` and a `for`](../../documentation/collections/arrays.md#items-chosen-with-if-and-for) add items to every list literal: arrays, sets and maps.

```fa
let menu = [
	"Open"
	if canSave { "Save" }
	for file in recentFiles { file.name }
]
```

The checker turns them into ordinary code that fills the list, so the engines did not change: see the [literals of arrays](../checker.md#524-arrays). The [decision](../decisions.md#build-the-items-of-a-list-with-if-and-for) gives the reasons, and [components](Implement%20components.md) need it for their trees.

The programs are in `list-items` at levels [2](../../conformance/level-2/list-items/), [3](../../conformance/level-3/list-items/), [5](../../conformance/level-5/list-items/) and [6](../../conformance/level-6/list-items/).

## What it covers

- They nest, and a block of an `if`, a `for` or a `when` can end with `...list`.
- The type of the literal, with and without an expected type, and the facts about its length.
- The entries of a map, the items of a set, items that own a resource, `try` and `await` in a block, and a failure in the middle of a list.
- `break` and `continue` that target such a `for` are errors.
- `fa format` keeps one level of indentation when the last field of a named literal is a list over several lines and the other fields fit on the first line. See the [component design](../components.md#34-children-are-an-ordinary-list).
