---
status: backlog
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

## Proposal

Let a field named by `mutates` move when the function assigns it again on every path, before it ends, waits, throws, or gives the parameter to another function. The caller sees nothing: the field has a value at each moment when it can look.

A function of the library, `take(queue.items, [])`, would do the same without a new rule in the checker, but it says less clearly what happens and does not cover a value that comes back later.

## Acceptance

- The program above compiles, without a copy in the IR.
- A path that leaves the field empty is an error that names the path: a `return`, a `throw`, an `await`, a call that receives the parameter.
- A resource keeps the rule of [its destructor](../../documentation/advanced/memory-management.md): its fields never move.
