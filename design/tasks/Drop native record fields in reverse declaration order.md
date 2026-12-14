---
status: todo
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
