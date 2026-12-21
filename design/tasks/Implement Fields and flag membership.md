---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, types, fields]
ids: ["23"]
---

# Implement Fields and flag membership

Give [Fields](../../documentation/types/fields.md) a bit-set representation shared by the interpreter and generated JavaScript. Separate the membership rule for flags from membership in other collections.

## Acceptance

- Construct empty and populated sets, add and remove flags, and compare `is in` tests with expected results.
- Cover compatible structural declarations, reordered flags and an unknown flag. Compare both engines across a representation boundary.

## Result

`cd636fbad`

The engines use the flag order carried in the IR. Tests include nested paths, structural reuse, set operations, membership, names and the wide representation.
