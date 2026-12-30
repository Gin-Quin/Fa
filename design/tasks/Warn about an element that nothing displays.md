---
status: backlog
priority: P3
milestone: beta
area: Components
tags: [components, diagnostics]
ids: []
---

# Warn about an element that nothing displays

In a [list of elements](../../documentation/advanced/components.md#the-tree), the block of a `for` or an `if` gives its last expression. An element written before it is computed and lost, without a message:

```fa
for item in menu.items {
	Text { value = item.label } -- lost
	Text { value = item.price }
}
```

Report an element whose value nothing uses, and advise `...[ … ]` to add several.
