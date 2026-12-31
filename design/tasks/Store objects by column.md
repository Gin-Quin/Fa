---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-7, collections, native, performance]
ids: []
depends-on: ["[[Store objects in pools]]"]
---

# Store objects by column

[`Columnar` and `GrowingColumnar`](../../documentation/collections/columnars.md) have the rules of a [pool](../pools.md) and one contiguous run for each field. They only make a program faster, so they come after [threads](Run%20code%20on%20several%20threads.md).

The difficulty is a reference to an element, which is an address on native. The fields of an element of a columnar have no common address. Two designs, on 30 December 2026:

| | A slot instead of an address, written by the lowering | An address that only native code knows how to read |
| --- | --- | --- |
| A columnar in the IR | a record of pools, one for each field | one more storage of an array |
| `use person = people[…]` | a name for the collection and a slot | a pointer in an aligned page: the page gives the columns, the offset gives the slot |
| `person: Person in people` | an integer | a pointer, and a mark on the parameter |
| `person: Person` | a copy of the fields, written back after a change | the same |
| What the engines learn | to print and compare the rows | nothing in the interpreter and in JavaScript, everything on native |
| JavaScript | faster too, because its columns are arrays of numbers | the speed of a pool |

The second one is smaller and leaves the checker alone. It was **done on 31 December 2026**: [the design](../native-code.md#columnars) has the layout and the measures. A loop that reads one field of a million objects is five times faster than over a pool.

- A function that receives an element is written again for it, instead of a mark on its parameter or a copy at each call.
- Whole objects stay together in two cases, where an element needs one address: [the documentation](../../documentation/collections/columnars.md#implementation-details) names them.

[`OrderedColumnar`](Keep%20ordered%20objects%20by%20column.md) and [a loop for each page](Read%20a%20columnar%20page%20by%20page.md) come later.
