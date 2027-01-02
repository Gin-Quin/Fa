---
status: backlog
priority: P5
milestone: next
area: Library
tags: [library, collections]
ids: []
depends-on: []
---

# Split an array into groups of the same size

A program that sends its items a hundred at a time writes the indices itself:

```fa
mutable start = 0
while start < items.length {
	send(items[start..Math.min(start + 100, items.length)])
	start += 100
}
```

The smaller end of the last group is easy to forget. `Array.chunks(size)` would give each group, as a slice without a copy when a `for` reads it.

## Acceptance

- The last group holds the remaining items, an empty array has no group, and a size of zero is refused.
