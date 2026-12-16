---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, ownership, unions, collections, tasks, tests]
---

# Transfer selected union values into JavaScript collections

[Push a selected value into an array](../reviews/repros/alpha-replacement/push-selected.fa). The two calls insert a record holding a running task and a point whose original is then modified. Each must print 42. On `a5756760d` both package checks accept the program. Bun, Node and web builds stop with exit 101 while awaiting the task. [Use a pool instead](../reviews/repros/alpha-replacement/add-selected.fa) and the same engines print 42 then 43. Native O0 and O3 print 42 twice for each program.

Apply the [storage rule](../../documentation/advanced/memory-management.md#copies-moves-unique-values-and-shared-handles) to the value produced on each path. Transfer an owned task intact and keep the ordinary point independent. Cover both branch orders, a field taken from its owner, a branch that exits early, and an unreachable branch. Verify that each selected expression is evaluated once, with and without a binding for the result of `add`. Preserve diagnostics for attempts to duplicate a unique owner.

The same transfer is needed at the first owning store. Binding the selected result before insertion or using it as a literal element also loses the task. On the same build, 19 programs in six JavaScript configurations stop while waiting for the result. Include grouped, lifted, optional, throwing and nested choices. Check that the selected ordinary data is copied exactly once when required and that the other path has no effects. Verify the direct stores and the separate pool insertion route before closing this action.
