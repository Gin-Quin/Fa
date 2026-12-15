---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, ownership, unions]
---

# Keep copied JavaScript pool items independent

[Add a point to a pool of points and integers](../reviews/repros/alpha-replacement/add-union.fa), then change the original. [Copy a pool](../reviews/repros/alpha-replacement/copy-union.fa) and change only the new pool. Both must print 7 then 42. On `0d4542476` Bun and Node print 7 twice. Native O0 and O3 give the expected result. The same happens when [a generic function copies a pool of points](../reviews/repros/alpha-replacement/erased-record.fa), with no union.

Preserve [value semantics](../../documentation/advanced/memory-management.md) at insertion and when copying a pool directly or inside another value. Keep the references returned by [pool operations](../../documentation/collections/pools.md#stable-references) attached to the live entries. Check repeated equal entries, iteration, growth and removing one entry. A literal containing a point and an ordinary typed copy of a pool of points already work.
