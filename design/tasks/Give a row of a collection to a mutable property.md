---
status: backlog
priority: P4
milestone: next
area: Checker
tags: [checker, level-6, components]
ids: []
depends-on: ["[[Implement components]]"]
---

# Give a row of a collection to a mutable property

A mutable property takes a `state` or `mutable` value, another mutable property, or a field of one. It refuses `rows[index]` and the item of a loop (`REF021`), because an event can remove the row while the component that edits it is still on the display. A component that edits a row receives the value and a function:

```fa
for (id, row) in rows {
	RowEditor { row, onChange = (changed) => rows[id] = changed }
}
```

A write could reach the item by its key in a `Map`, or its reference in a `Pool`, and do nothing once the item is gone. Decide first whether a write that is dropped in silence is acceptable. A position in an `Array` stays refused, since another row can take it.
