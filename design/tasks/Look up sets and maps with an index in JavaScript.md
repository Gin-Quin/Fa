---
status: done
priority: P2
milestone: beta
area: Compiler
tags: [javascript, collections, components]
ids: []
---

# Look up sets and maps with an index in JavaScript

A [table](../javascript-output.md) is an array of entries, and `$keyIndex` read it from the start. Native code already had [an index of hashes](Look%20up%20sets%20and%20maps%20natively.md).

In JavaScript, a table of 16 entries or more now has [an index](../javascript-output.md#33-statements-and-values): a `Map` from each key that is a number or a text to its number in the order of insertion. Positions change after a removal, but this order does not, so a short search finds the entry and the removals needed no change.

Measured on 2026-12-29:

| | Before | After |
| --- | --- | --- |
| Bun: 20,000 keys added, read, replaced and removed | 1,580 ms | 78 ms |
| Chromium: 3,000 rows appear | 2,212 ms | 195 ms |
| Chromium: one more row after them | 680 ms | 19–30 ms |
| Bun: tables of 12 keys | 0.15 s | 0.15 s |

Records, tuples and collections used as keys keep the linear search.
