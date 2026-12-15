---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags:
  - ownership
  - tasks
  - native
  - wasm
---

# Drop native record fields in reverse declaration order

In [fields.foreign.fa](../reviews/repros/alpha-drops/fields.foreign.fa), the declared fields are `last`, `first`, `middle`. Both before the first turn and on normal return, [destruction](../../documentation/advanced/memory-management.md#lifetimes-and-destruction) should release `middle`, `first`, `last` (5, 7, 9, 3). At ff491602d native, wasm and native-freestanding release them in reverse name order (5, 3, 7, 9). Preserve forward iteration of array items. Check plain resources and destructured parameters too.

Permute only the declared fields in that example. Across all six permutations at `70d392588`, native O0 and O3 always print 5, 3, 7, 9. Only one order is correct. Vary the declaration independently of the initializer and keep the two array items together in the order 7, 9. Repeat with [ordinary resources](../reviews/repros/alpha-drops/owner-fields.foreign.fa) and after transferring one field. Use the actual declaration even when two record types have the same shape.

For [distinct declarations with the same shape](Complete%20static%20type%20field%20enumeration.md), do not use a single field order keyed only by the structural type. At `2a9245a89`, declaring the fields as `a, b` in one record and `b, a` in another makes both print in the second order on native. Both still release `b` first. Also preserve [recursive destruction order](Agree%20on%20recursive%20destruction%20order.md) without increasing stack use with the length of the chain.
