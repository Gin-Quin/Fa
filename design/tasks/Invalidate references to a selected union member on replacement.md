---
status: blocked
priority: P1
milestone: alpha
area: References
tags: [references, unions, checks, ownership]
depends-on: ["[[Invalidate stale field facts after record writes]]"]
---

# Invalidate references to a selected union member on replacement

An alias that requires a particular [union payload](../../documentation/advanced/reference-checking.md) cannot survive replacement of that payload. At `13a1a2b7c` the standalone checker and both package analysis paths accept the last read in this function.

```fa
type Choice = Union { Running = { job: Task<Integer> }, Idle = { count: Integer } }
function probe = (input: Choice, replacement: Choice) => {
    mutable box: { slot: Choice, other: Integer } = { slot = input, other = 0 }
    if box.slot is not Choice.Idle { return }
    use view: Choice.Idle = box.slot
    box.slot = replacement
    console.log(view.count)
}
```

Supply an idle value and a running task. Expect `REF001` on the use of `view`. Test a direct write, a batch, whole-record replacement and replacement through an alias. An unchanged field and a write to `other` must keep the reference usable. Retesting the slot cannot restore the old reference. Check a fresh binding, reuse, nested projections, calls and implicit loans.

Distinguish a reference to the complete slot from one to a particular member. Removing the annotation currently gives `TY021` on `count` after replacement. A whole-slot reference can still read the new tag. Preserve that distinction. Verify [ownership after selection](Respect%20proved%20named%20alternatives%20in%20ownership%20checks.md) with and without explicit copies. A live owner must never become copyable through an obsolete reference.
