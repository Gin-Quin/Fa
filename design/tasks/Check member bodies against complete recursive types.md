---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, recursion, tasks, tests]
---

# Check member bodies against complete recursive types

```fa
type Left = { task: Task<Integer>, next: Right? }
type Right = {
	x: Integer
	next: Left?
	function clone = (x: Right): Right => copy x
}
```

On `8cf0cddbc` the checker accepts this copy in a standalone file and through both package paths. Put `Right` first and the same method gets `MEM002` and `MEM003`. An ordinary function outside the two types is refused in either order. The [unique task](../../documentation/advanced/memory-management.md) is reachable through `next` in all of them.

Check the method against complete recursive targets. Refuse copying the whole argument, the receiver or its optional child, preserving the existing diagnostics. Repeat with a third type between `Left` and `Right`. Use a string instead of the task to check legal copies. Also exercise [recursive applications forwarding their arguments](Reject%20recursive%20type%20applications%20that%20change%20their%20own%20arguments.md) before accepting newly legal records.

A default can request the function while its owner is still being built. Add `f = Right.clone` to `Left`, or annotate that field as `(x: Right) => Right`. On `723e1a46f`, the checker still accepts the copy with `Left` first. The reverse order adds `E-OBJ-5` even with the string control. Check this demand separately from the ordinary walk before allowing newly legal recursion.
