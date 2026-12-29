---
status: todo
priority: P2
milestone: beta
area: Compiler
tags: [javascript, collections, components]
ids: []
---

# Look up sets and maps with an index in JavaScript

A [table](../javascript-output.md) is an array of entries, and `$keyIndex` reads it from the start. Native code has [an index of hashes](Look%20up%20sets%20and%20maps%20natively.md).

The library keeps the instances of a display in maps, so this decides how long a list can be in a page. Measured with Bun on 2026-12-29, on rows of two elements: 1,000 rows appear in 95 ms, and one more row after 3,000 takes 712 ms.

Keep a JavaScript `Map` from each key that is a number or a text to its position, beside the entries. What to solve:

- a removal moves the entries after it, and the generated code writes some removals itself, with `splice`;
- a copy of a table shares nothing, so its index is made again, or only when something looks for a key;
- the other keys, compared by their fields, keep the present search.

Measure `packages/std/library/ui/Element.display.fa` first: a list that changes looks each child up in several maps.
