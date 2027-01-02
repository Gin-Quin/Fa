---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, optionals, facts]
ids: []
depends-on: []
---

# Narrow an optional whose field was compared

A comparison of `order?.count` with a number that isn't `none` proves that `order` holds a value, but the branch doesn't know it:

```fa
function read = (order: Order?): String => {
	if order?.count == 3 { return order.name } -- error: E-OPT-1
	""
}
```

The condition must be `order is not none and order.count == 3`, which says twice the same thing. TypeScript narrows the first form.

## Acceptance

- `==` with a value whose type has no `none`, and `is` with a type or a literal other than `none`, narrow each part before a `?.`.
- `order?.count != 3` narrows nothing in its branch, and narrows `order` after it when the branch leaves.
