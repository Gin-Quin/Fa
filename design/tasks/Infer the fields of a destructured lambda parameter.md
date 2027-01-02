---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, functions, types]
ids: []
depends-on: []
---

# Infer the fields of a destructured lambda parameter

A lambda infers the type of its parameter from the function that receives it, but not when it takes the fields of this parameter:

```fa
let orders = [{ count = 1, name = "tea" }]
orders.map((order) => order.count) -- accepted
orders.map(({ count }) => count) -- error: FN061
orders.map(({ count }: Order) => count) -- accepted
```

The type of the item is as well known in the second line as in the first one. A program that takes two or three fields has to give a name to a type that is used once, or to write `order.` before each field. The compiler in Fa writes such a type about fifteen times.

## Acceptance

- The second line compiles, also with names of its own (`{ count as quantity }`), a rest and a tuple.
- Without a function that gives the type, `FN061` still asks for it.
