---
status: done
priority: P2
milestone: beta
area: Checker
tags: [checker, ownership, performance]
ids: []
depends-on: []
---

# Move a field that the function assigns again

A function that changes a parameter cannot take one of its fields, even when it puts another value there at once:

```fa
type Queue = { items: Array<String> = [] }

function drained = (queue: Queue): Array<String> mutates queue.items => {
	let items = queue.items -- error: MEM004
	queue.items = []
	items
}
```

It writes `copy queue.items`, so the whole array is duplicated, then the first one is freed. A local owner has the right rule already: [a field can move, and the owner is whole again once the field is assigned](../../documentation/advanced/memory-management.md#partial-field-moves).

The compiler written in Fa has about 40 places like this one: it takes the state of a loop, of a branch or of a list, starts from an empty one, and puts the first one back. Rust writes `std::mem::take` there.

## Result

[A function can take a field that it `mutates`](../../documentation/advanced/memory-management.md#partial-field-moves), when it assigns the field again on every path before it ends, throws or waits. The caller sees nothing: the field has a value at each moment when other code can look, and a call that could reach the argument another way was already refused.

- The program above compiles, and its [IR](../../conformance/ir/level-3/lent-parts.ir) says `move`. [The accepted programs](../../conformance/level-3/moves/replaced-field.fa) hold swaps, branches, rounds of a loop, the data of a union and a local that a closure changes.
- A path that leaves the field without a value is [an error that shows its end](../../conformance/level-3/moves/replaced-field-errors.fa): a `return`, a call that throws, an `await`, the end of the function. A read in between is the usual `MEM002`.
- A resource keeps its rule, as a field and as an owner. So does an item of a list, which cannot leave a hole: `queue.rows[0]` moves only if `queue.rows` itself is assigned again.

A function of the library, `take(queue.items, [])`, was the other choice. It says less clearly what happens, and does not cover a value that comes back later.
