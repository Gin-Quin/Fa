---
status: todo
priority: P1
milestone: alpha
area: References
tags: [references, ownership, iteration, effects, reactivity]
---

# Record each borrowed place in destructuring patterns

Each borrowed binding designates its own projected place. Retain all possible origins, the field or tuple path, bounds and whether a mutation is allowed. Preserve the independence of owned parts, copies and character values.

- On `1a904fba1` the [destructured parameter](../reviews/repros/alpha-derived/formal.fa) is read after its owner is cleared. The corresponding read of `item.name` on a named parameter gives `REF001`. Enforce the same rule with and without a helper.
- A [write to the second loop binding](../reviews/repros/alpha-derived/loop-allowed.fa) reports `REF014` and `EFF011` despite a valid effect. The [named element](../reviews/repros/alpha-derived/loop-named-allowed.fa) works. Swapping the field order changes the inferred effect. Require the precise field in either order. Without a declaration both should report `EFF003`.
- Check [observer reads of both fields](../reviews/repros/alpha-derived/observe.fa), including captures, and preserve [copied string characters](../reviews/repros/alpha-derived/string-chars.fa). See [observer lifetime checks](Track%20external%20references%20in%20derived%20values.md).

Apply the [destructuring rules](../../documentation/operations/destructuring.md) before checking reads and writes. The [runtime and evaluator writes](Preserve%20places%20for%20destructured%20loop%20variables.md) also need these places.
