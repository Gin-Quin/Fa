---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, collections, ownership, unions]
depends-on: ["[[Write to the iterated JavaScript pool entry]]", "[[Copy ordinary items in JavaScript array spreads]]"]
---

# Keep copied JavaScript pool items independent

[Add a point to a pool of points and integers](../reviews/repros/alpha-replacement/add-union.fa), then change the original. [Copy a pool](../reviews/repros/alpha-replacement/copy-union.fa) and change only the new pool. Both must print 7 then 42. On `0d4542476` Bun and Node print 7 twice. Native O0 and O3 give the expected result. The same happens when [a generic function copies a pool of points](../reviews/repros/alpha-replacement/erased-record.fa), with no union.

Preserve [value semantics](../../documentation/advanced/memory-management.md) at insertion and when copying a pool directly or inside another value. Keep the references returned by [pool operations](../../documentation/collections/pools.md#stable-references) attached to the live entries. Check repeated equal entries, iteration, growth and removing one entry. A literal containing a point and an ordinary typed copy of a pool of points already work.

Keep the iterated pool stable when its original binding is reassigned. For `one = [2, 4]` and `two = [10, 20]` of type `Pool<Integer>`, bind `mutable use chosen = one`. In `for n in chosen`, run `reuse chosen = two`, bind `use alias = n` and print both `n` and `alias`. Require one `2 2` and one `4 4` in either order, as on `723e1a46f`. An assignment through the loop must update only `one`. Repeat with a record in a mixed pool. Conversely, writing to an entry through another reference into the same pool must be visible to the loop.

[Move a pool with a running task](../reviews/repros/alpha-replacement/move-task.fa) through a reference to a destination. Take the entry and await it. Require 42, as on `723e1a46f`. Copying the task object can leave the waiter blocked forever. Cover direct assignment, a literal on the right, a task inside an item and a pool inside a record. In each case preserve the original task and its outcome. In contrast, [assigning a filtered pool](../reviews/repros/alpha-replacement/assign-filter.fa) and mutating a retained item must leave the original at 42 while the result reaches 43. On `723e1a46f` both reach 43 in JavaScript.

Include a moved field, a conditional producing an owned result and a map value with an outstanding reference. Check a single evaluation of the collection expression and a single copy when one is needed. A retained entry in a filtered collection must be independent even when assigned through a reference.

Check [writes through the iterated slot](Write%20to%20the%20iterated%20JavaScript%20pool%20entry.md), [mixed insertions](Transfer%20selected%20union%20values%20into%20JavaScript%20collections.md) and [arrays built with spreads](Copy%20ordinary%20items%20in%20JavaScript%20array%20spreads.md) before changing whole-pool copies. A newly allocated container can still hold references into another value. Test an array made by collecting an iterator, a projection of an explicit copy, an optional containing a moved field and a conditional with a constant choice. Copy each retained ordinary value once and transfer each selected task intact.
