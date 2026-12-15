---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, recursion, checks, tests]
depends-on: ["[[Reject recursive type applications that change their own arguments]]"]
---

# Complete recursive applications requested before their target

```fa
type Left<T> = { task: Task<Integer>, next: Right<T>? }
type Right<U> = { x: U, next: Left<U>?, type Concrete = Right<Integer> }
function other = (y: Right<Integer>): Right<Integer> => copy y
```

On `9a7b301f4` both declaration orders give `GN020` even though the [recursive application](Reject%20recursive%20type%20applications%20that%20change%20their%20own%20arguments.md) forwards its arguments unchanged. Allowing that forwarding alone makes this copy pass with `Left` first. The reverse order correctly gives `MEM002` and `MEM003`. The unused alias requests a concrete type while one of its recursive targets is still missing. The copy is outside both declarations, so [delaying member bodies](Check%20member%20bodies%20against%20complete%20recursive%20types.md) alone cannot fix it.

Complete each waiting application with its own arguments as soon as its target is available. Check both generic and concrete references before any ownership decision and after merging a reader. Verify the two orders with and without the alias, repeated requests, captured parameters, three linked records and both package paths. A string field in place of the task must allow the copy. Check work against the affected applications as unrelated declarations grow.
