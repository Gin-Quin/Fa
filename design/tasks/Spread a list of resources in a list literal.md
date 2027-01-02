---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, collections, ownership]
ids: []
depends-on: []
---

# Spread a list of resources in a list literal

A list of structures gives its items to `[...others]` at its last use, as it does to [`push(...others)`](../../documentation/collections/arrays.md#adding-and-removing-items). A list of resources does so only for `push`. The documentation [refuses the literal](../../documentation/advanced/memory-management.md#unique-values), even when nothing reads the list afterwards:

```fa
function gathered = (first: Array<Integer>): Array<File> => {
	let others = opened(first)
	mutable files: Array<File> = []
	files.push(...others) -- the files move
	files
}

function spread = (first: Array<Integer>): Array<File> => {
	let others = opened(first)
	[...others] -- error: MEM003
}
```

The refusal dates from when a literal read the items one by one. It now uses the same [operation of the intermediate representation](../intermediate-representation.md) as `push`, which moves the whole list.

## Proposal

Apply the rule of `push` to the literal. Nothing that compiles today changes meaning. The spread of an object (`{ ...holder }`) has the same limit: decide both together.

## Acceptance

- The function `spread` compiles, and each file is closed once.
- A list read afterwards stays `MEM003`.
