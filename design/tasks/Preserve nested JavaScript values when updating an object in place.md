---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, references, assignments, concurrency]
depends-on: ["[[Preserve JavaScript references to a replaced union value]]"]
---

# Preserve nested JavaScript values when updating an object in place

[Replace a box through a reference](../reviews/repros/alpha-replacement/atomic-alias.fa). The new box holds a different shared counter. Incrementing that counter must leave the original at 1 and show 4 through both references to the new counter. Bun and Node on `0d4542476` print `4 3 4`. Native O0 and O3 print `1 4 4`. Writing directly to a local without a live reference gives the expected result on all four builds.

[Change an inner union from one record to another](../reviews/repros/alpha-replacement/fields-alias.fa). The same JavaScript builds retain the old `code` field beside `next` and report unequal values. Require only `next = 3` and `true`. Preserve the reference to the parent while respecting each child's representation and [shared identity](../../documentation/advanced/memory-management.md). Check compatible ordinary fields, unequal collection lengths and deep values. Recheck references to the whole nested union after [union replacement](Preserve%20JavaScript%20references%20to%20a%20replaced%20union%20value.md).
