---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, ranges, lowering]
ids: ["20b"]
depends-on: ["[[Integrate array operations in the IR and engines]]", "[[Handle unproven array indices and get]]", "[[Support Range values]]"]
---

# Check and lower array slices

Translate [array slices](../../documentation/collections/arrays.md#slicing-and-copying) from a literal or stored range into proven half-open bounds and a `slice` operation.

## Acceptance

- Evaluate the receiver and bounds once. Exercise omitted, negative, inclusive and exclusive endpoints and an empty slice.
- Cover invalid bounds, propagated and handled `IndexError`, and independent writes to nested items in the source and result.

## Result

`a02516efb`

The [copy test](../../conformance/level-1/arrays/slices-copy-their-nested-items.fa) changes each side independently. Stored ranges and dynamic endpoints use the same signed bounds as direct slices.
