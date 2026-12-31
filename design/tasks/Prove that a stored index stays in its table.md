---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, contracts, arrays, performance]
ids: []
depends-on: []
---

# Prove that a stored index stays in its table

[A precondition](../../documentation/functions/contracts.md) proves an index that a function receives. Nothing proves one that a value holds, even when its table only grows:

```fa
type Table = { kinds: Array<Kind> }
type Field = { name: String, valueType: Integer }

function kindOf = (table: Table, field: Field): Kind => table.kinds[field.valueType] -- error: E-ERR-3
```

Every table of the compiler written in Fa is read this way: a node, a type, a local or a block is a number that the table gave when it added the item, and no item ever leaves. The code calls `at(items, index)`, which stops the program when the item is missing. It has more than 1,200 such calls, each with a test that never fails.

## To decide

- Whether the cost is worth a rule. Measure it first: build the compiler with an `at` that tests nothing and compare the instructions.
- One candidate: a type of index that only an addition to one table gives, as `add` gives the reference to a value of a [pool](../../documentation/collections/pools.md). A table that only grows needs no other proof.

## Acceptance

- The answer is written in [contracts](../contracts.md), even if it is no.
