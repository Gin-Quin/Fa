---
status: done
priority: P3
milestone: beta
area: Checker
tags: [checker, ownership, loops]
ids: []
depends-on: []
---

# Give the items of a collection to a loop

Loops used to borrow every item, even at the last use of a local array. In this example, `all.push(item)` failed with `MEM004` even though `rest` belongs to the function.

```fa
function flat = (parts: Array<Array<Array<Integer>>>): Array<Array<Integer>> => {
	mutable rest = copy parts
	mutable all: Array<Array<Integer>> = []
	for part in rest {
		for item in part { all.push(item) }
	}
	all
}
```

To transfer resources in order, a program had to pop the items from the end and reverse the result.

## Acceptance

- The program above compiles. Neither loop copies any items.
- `break`, `return` and an error drop the items that the loop did not reach, once each.
- Reading the collection after the loop keeps its items borrowed and preserves the original diagnostic.

## Result

`191c58c78` · [Ownership rules](../../documentation/advanced/memory-management.md#iteration-and-ownership) · [Lowering](../lowering.md#5-ownership)

Both compilers let a sequential loop take whole items from a local `Array` or `InlineArray` at its last use when the body needs ownership. Read-only loops keep borrowing. The [nested loops](../../conformance/level-3/moves/iteration-nested.fa) move each `part` and `item` in order. The [lowering test](../../packages/lowering/tests/lowering.rs) checks that the only copy on either target is the explicit `copy parts` of the borrowed parameter.

The [resource tests](../../conformance/level-3/destroy/taken-loop.foreign.fa) verify destruction order and exactly one drop per item across `continue`, `break`, `return` and errors. A [later read](../../conformance/level-3/moves/iteration-errors.fa), including through an alias or in a handler, keeps `MEM004` for a transfer like `all.push(item)`.
