---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, types, numbers]
ids: []
depends-on: []
---

# Accept any number as the result of a stored comparator

The comparator of `sort` gives an `Integer`, a `Float` or a `BigInt`, and only its sign is read. No type of the language says the same for a function that a program stores:

```fa
type Comparator<Item> = (first: Item, second: Item) => Integer | Float -- error: TY040
```

Two numbers can't be told apart in a union, which is right for a value. So a type that keeps a comparator needs a parameter for its result: with [`PriorityQueue`](../../documentation/collections/priority-queues.md), a search by distance writes `PriorityQueue<Step, Float>`, where `sort` asks for nothing.

## To decide

Three ways:

- **Keep the parameter.** Its default, `Integer`, suits most programs, and an error at the comparator tells the others that a `Float` is not an `Integer`.
- **Infer it from the comparator**, when an object literal gives a value to a field whose type names the parameter. `PriorityQueue<Step>` would still have to mean something when the literal is empty.
- **A type for the order of two items**, which accepts any number and only has a sign. It is one more name to learn.

The first one costs nothing. Count the programs that meet it before choosing another.

## Acceptance

- The answer is written in the page of the [priority queues](../../documentation/collections/priority-queues.md).
