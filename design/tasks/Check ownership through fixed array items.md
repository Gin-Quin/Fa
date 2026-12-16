---
status: blocked
depends-on: ["[[Respect proved named alternatives in ownership checks]]", "[[Check the value copied before widening]]"]
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, arrays, tasks, tests]
---

# Check ownership through fixed array items

A [record containing a fixed array of tasks](../reviews/repros/alpha-ownership/carray-flat.fa) can be copied on `723e1a46f`. So can a [recursive record](../reviews/repros/alpha-ownership/carray.fa) holding a task through an optional element. Standalone and both package analysis paths accept these. Require the same refusal as for the corresponding `Array` programs, with `MEM002` on the attempt and `MEM003` on the copied value. Plain strings still copy.

[Fixed arrays](../../documentation/advanced/foreign-code.md) own their elements. Follow the actual item for each relevant [ownership check](../../documentation/advanced/memory-management.md#unique-values) in ordinary and recursive types. Cover transfers, projections, nested collections, destructors and one-time cleanup. Keep callable signatures, references and shared handles distinct. Verify the [member order cases](Check%20member%20bodies%20against%20complete%20recursive%20types.md) with a fixed array in place of the task. Exercise every declaration order.

Keep [an integer widened at its destination](../reviews/repros/alpha-ownership/fixed-wider.fa), [an excluded task alternative](../reviews/repros/alpha-ownership/fixed-narrow.fa) and [an array of the idle member](../reviews/repros/alpha-ownership/fixed-mask.fa) copyable. All three pass on `a5756760d`. Check [which data the operation keeps](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md). Preserve refusal of the corresponding live owner.

Verify cleanup with [two resources](../reviews/repros/alpha-ownership/fixed-drop.foreign.fa) and [two tasks](../reviews/repros/alpha-ownership/fixed-task.fa). In packages on `a5756760d`, use a `main.fa` entry calling the exported helper in `play.foreign.fa` for resources, or an async entry for tasks. Bun, Node and web, with and without minification, omit both drops and print both late messages. Native O0 and O3 print `length 2`, `drop 2`, `drop 1`, `done` for resources and just `length 2`, `done` for tasks. Require each fixed item to be destroyed once and each task to be cancelled at scope exit. Check nested holders and a yield before exit. Ordinary `Array` controls already drop both items in forward order and cancel both tasks everywhere.

The trial at `8ef31b0f1` follows a fixed item in the shared ownership query. It restores the two missing copy refusals above. It also rejects all three legal copies. In the [widened integer](../reviews/repros/alpha-ownership/fixed-wider.fa) example, replace the local assignment with a call taking the wider type or with a function returning it. Both forms fail in the trial. The corresponding `Array` examples already fail before the change. Verify which alternatives remain and which value is copied before enabling the item check.
