---
status: todo
priority: P2
milestone: alpha
area: Native
tags: [native, arrays, collections, ownership, tests]
---

# Compile array spreads on native

[Build an array from a spread](../reviews/repros/alpha-replacement/spread.fa) at O0 and O3. Both package checks on `a5756760d` accept the source. Both builds reject spreading into an array. The same program with `[items[0]]` builds and prints 42 in the original and 43 in the result.

Compile [array construction](../../documentation/collections/arrays.md#construction-with-structure-items) with the same item conversions, ownership and diagnostics as other array literals. Check empty, mixed and repeated spreads, source evaluation once in written order and partial construction on an early exit. Cover scalar and record items, an explicitly copied structure, and a [parent containing a task](../reviews/repros/alpha-replacement/spread-parent.fa). Verify independent values and one cleanup per owner. The [JavaScript behavior](Copy%20ordinary%20items%20in%20JavaScript%20array%20spreads.md) needs a separate correction.
