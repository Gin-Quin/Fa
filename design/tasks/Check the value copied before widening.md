---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, unions, tests]
---

# Check the value copied before widening

An [integer copied into a wider union](../reviews/repros/alpha-workers/ownership/widen-task.fa) also gets `MEM003` and a secondary `MEM002`. Expect `true`.

[Select a point for insertion](../reviews/repros/alpha-workers/ownership/widen-selected.fa). Both branches supply a plain point. Only the destination also admits a holder of a task. On `a5756760d` both checks report `MEM002` and `MEM003`. Without the holder alternative, Bun prints the expected 42 twice despite modifying the source. Keep that result with the wider destination. Also check a moved holder on the other branch and an explicit copy of a point. Preserve the refusal for an explicit copy of the holder.

Use the actual converted value at an explicit copy. A destination that also accepts an owner does not make an integer own a task. Preserve the selected union tag and the representation required for the destination. Check locals, parameters, returns, insertion, nested copies and optional values. Cover both branch orders, a borrowed point, an already copied point and a transferred owner. Require one evaluation per selected operand, independent copies, correct destruction and task completion on all targets. Retain the refusal when the copy itself can include an owner. Check [generic and discarded fields](Accept%20copies%20and%20stores%20of%20data%20after%20excluding%20unique%20alternatives.md) separately.
