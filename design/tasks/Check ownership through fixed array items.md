---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, arrays, tasks, tests]
---

# Check ownership through fixed array items

A [record containing a fixed array of tasks](../reviews/repros/alpha-ownership/carray-flat.fa) can be copied on `723e1a46f`. So can a [recursive record](../reviews/repros/alpha-ownership/carray.fa) holding a task through an optional element. Standalone and both package analysis paths accept these. Require the same refusal as for the corresponding `Array` programs, with `MEM002` on the attempt and `MEM003` on the copied value. Plain strings still copy.

[Fixed arrays](../../documentation/advanced/foreign-code.md) own their elements. Follow the actual item for each relevant [ownership check](../../documentation/advanced/memory-management.md#unique-values) in ordinary and recursive types. Cover transfers, projections, nested collections, destructors and one-time cleanup. Keep callable signatures, references and shared handles distinct. Verify the [member order cases](Check%20member%20bodies%20against%20complete%20recursive%20types.md) with a fixed array in place of the task. Exercise every declaration order.
