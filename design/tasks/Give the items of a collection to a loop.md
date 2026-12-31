---
status: backlog
priority: P3
milestone: beta
area: Checker
tags: [checker, ownership, loops]
ids: []
depends-on: []
---

# Give the items of a collection to a loop

A loop lends its items, even when nothing reads the collection after it:

```fa
function flat = (parts: Array<Array<Array<Integer>>>): Array<Array<Integer>> => {
	mutable rest = copy parts
	mutable all: Array<Array<Integer>> = []
	for part in rest {
		for item in part { all.push(item) } -- error: MEM004
	}
	all
}
```

Without a copy, a program has to empty the list from its end, then put the items back in order:

```fa
while let part = rest.pop() { found.push(part) }
found.reverseInPlace()
```

It is slower, it hides what the code does, and a list of resources has no other way.

## Proposal

When a loop goes over a local collection at its last use, its variable owns the item: the items move out one by one, and the loop drops those that remain after a `break`. The rule of the last use already decides this for a field or a whole value. No new word is needed.

## Acceptance

- The program above compiles once the loop takes `rest`, and copies nothing.
- `break`, `return` and an error drop the items that the loop did not reach, once each.
- A collection read after the loop keeps the present rule, with the present message.
