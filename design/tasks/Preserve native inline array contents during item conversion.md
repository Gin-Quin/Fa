---
status: todo
priority: P1
milestone: alpha
area: Collections
tags: [collections, native, records, unions]
---

# Preserve native inline array contents during item conversion

[Convert one stored row](../reviews/repros/alpha-projections/inline-narrow-1-contents.fa) to a record with one retained field. On `0d4542476` native accepts the program. The standalone executable prints `[{ kept = 42 }]` at O0 and exits with status 139 in three of three runs at O3. An equivalent package exits with status 133 at O3. Reading only the length gives 1 at O0 and 0 at O3.

[Increase capacity to three](../reviews/repros/alpha-projections/inline-narrow-3-count.fa). Both native levels print 0 instead of 1. With [a union destination](../reviews/repros/alpha-projections/inline-union-1-count.fa), the standalone executable prints 0 at O0 and exits with status 139 at O3. [An already matching union](../reviews/repros/alpha-projections/inline-exact-union-3-count.fa) gives 1 on both builds. Equivalent packages pass both analysis paths. Bun and Node preserve the count.

Keep the [initialized prefix](../../documentation/collections/inline-arrays.md#construction), convert every live item to its checked destination and skip unused slots. Exercise empty, partly filled and full arrays, explicit copies and implicit returns. Check the original source, values, field ownership and exit status at both levels. The [wider collection conversion](Convert%20collections%20of%20wider%20records%20on%20native.md) tracks forms that fail to compile. These inline conversions already produce an executable.
