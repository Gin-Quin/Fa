---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, modules, checks]
---

# Propagate generic copy checks through import cycles

In [this chain](../reviews/repros/alpha-callable/first/main.fa) the [even](../reviews/repros/alpha-callable/first/left.fa) and [odd](../reviews/repros/alpha-callable/first/right.fa) steps alternate between two modules. Step 13 copies a parameter. On `1a904fba1`, passing a task directly to step 12 or 13 gives `MEM003`. Calling step 0 passes in a standalone file and in a package.

Propagate copy requirements to a fixed point in each cyclic unit before diagnostics and interface publication. On edit, removing the only store must remove the requirement throughout the cycle. Test a read-only chain, both import orders, parallel builds and edits against fresh analysis. Returning the argument by value still requires a copy.
