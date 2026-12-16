---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, recursion, tasks, tests]
depends-on: ["[[Resolve forward function references in object field defaults]]", "[[Check ownership through fixed array items]]", "[[Resolve Self through its declaring type]]", "[[Retain the declaration that supplies nested type names]]", "[[Index enclosing type declarations during key construction]]"]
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

[References in field defaults](Resolve%20forward%20function%20references%20in%20object%20field%20defaults.md) can also come from a third declaration.

```fa
type A = { b: B?, c: C? }
type B = { a: A?, function clone = (x: C): C => copy x }
type C = { task: Task<Integer>, f = B.clone }
```

On `723e1a46f` the order shown gives both expected diagnostics. Putting `C` first loses both, and putting `B` first adds `E-OBJ-5`. Test all six orders with both the task and a string. Also let `A` hold a task and a reference to `B.clone`, with `B.clone` copying a `B` and a second method reading `A.b`. Resolving that valid field read must still leave the invalid copy diagnosed.

Verify the two actions together. Publishing just the function name while checking its body immediately can turn a rejected example into an accepted copy. A stored callable does not store a value of each parameter or return type. Check a default that invokes the function separately, including when its return type is inferred.

Keep the combined change private through [forward references](Resolve%20forward%20function%20references%20in%20object%20field%20defaults.md). In addition to ordinary and optional record members, verify that a fixed-size C array containing an unsettled element cannot yield a definitive negative for a pending storage question. Preserve the supported depth of [long analysis chains](Avoid%20stack%20overflow%20in%20long%20analysis%20chains.md) when function-type aliases and optional record fields occur together.

Measure analyzer cost with many independent methods and with unrelated declarations. Use paired release builds, the same source, and alternating order. At 1,000 methods an iterative ownership query with an inline set still leaves a 13.7% median slowdown against the earlier private implementation in 19 of 20 pairs. The earlier hash-set revision matches the initial implementation in storage visits. Check that count separately for the inline variant. Check type owner lookup separately, including the repeated decoding of syntax for unrelated methods. Keep the depth checks and compare edits, undo and cold analysis.

On `a0bf80994`, checking member bodies only once every type being built is complete fixes the first example in both orders, with a third type between the two, in a nested type and in a local type. It also loses both diagnostics of the `A`, `B`, `C` example when `A` comes first: `C` then demands `B.clone` through its default while `C` is incomplete. The 33 lines are not a landing on their own. Land them with [forward references](Resolve%20forward%20function%20references%20in%20object%20field%20defaults.md) in one change.
