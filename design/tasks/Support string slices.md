---
status: blocked
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, strings, ranges, ir]
ids: ["22c"]
depends-on: ["[[Check string indexing and iteration]]", "[[Check and lower array slices]]"]
---

# Support string slices

Extend `slice` to [strings](../../documentation/values/strings.md#indexing). Reuse the normalization and bounds checks for arrays.

## Acceptance

- Test omitted endpoints, a reversed range, negative endpoints and an inclusive upper bound equal to the length.
- Cut a surrogate pair in half and join the two halves again. Preserve the units internally and check lone surrogates at output.
