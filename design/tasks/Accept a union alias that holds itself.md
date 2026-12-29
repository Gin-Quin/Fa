---
status: backlog
priority: P3
milestone: beta
area: Checker
tags: [checker, level-3, types]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Accept a union alias that holds itself

```fa
type Json = String | Integer | Array<Json> -- error: MEM001
```

The error says that this type has no finite value, which is false: a `String` is one. [Recursive types](../checker.md#8-level-3) reserve a slot for an object, a named union and an `Array` while their declaration is read. A union has none, so the cycle stops at `Json` itself.

The same type works through one of them:

```fa
type Json = Array<Json | String | Integer>
type Value = { json: String | Integer | Array<Value> }
```

## Choices

- **Reserve a slot for the union.** Its members are flattened, sorted and compared by value when a union holds another one. The slot must be opened at each of these places, as an array that holds itself already is.
- **Give another message**, which says to name the alternatives (`Union { Text = String, Items = Array<Json> }`).

The first one is recommended, because this is how a program describes JSON.
