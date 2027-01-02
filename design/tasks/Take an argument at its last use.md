---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [compiler, ownership, performance]
ids: []
depends-on: []
---

# Take an argument at its last use

A parameter borrows, so a function that stores what it receives writes `copy item`. `Channel.send(item)` then copies an array that the caller never uses again.

When a function only copies a parameter to store it, the caller could give the value itself at its last use, and the copy would disappear. The function needs two versions, or a parameter that says who owns the value. Measure first how often a program meets this outside the library.

The compiler written in Fa met it in three forms (31 December 2026):

- **A record with one other field.** The copy happens even when the caller gives a value that nobody else reads:

  ```fa
  type Called = { name: String, parameters: Array<String>, test: String? = none }
  function unless = (called: Called, test: String): Called => Called { ...called, test } -- error: MEM004
  ```

- **A context built from its input.** The checker copies the syntax tree that the driver has just parsed for it: see [[Keep a borrowed value in an object]].
- **A function that gives back part of its argument**, such as the program that a check accepts. The caller now takes the parts itself.

## What a program can write today

A parameter whose type can hold a task [owns its argument](../../documentation/advanced/memory-management.md#unique-values). The [queue of the library](../../packages/std/library/collections/PriorityQueue.fa) uses this rule to keep the item that it receives, a resource included:

```fa
type Owned<Item> = Item | Task<Never>

function add = (self, item: Owned<Item>) mutates self => {
	if item is not Item { return }
	…
}
```

The caller gets the right messages: `MEM004` with the `copy` to write, or `MEM002` for a later use of a resource. But the type says something false, its branch never runs, and an error shows `Integer | Task<Never>` for a queue of integers. A mark on the parameter would say the same thing plainly, and `Channel.send` would stop copying.
