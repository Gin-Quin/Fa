---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, patterns, checks, tests]
depends-on: ["[[Check generic item copies in collection operations]]"]
---

# Check generic copies in destructuring patterns

Both package analysis paths on `a2895d6a0` miss `MEM003` at the task call in [a binding copying an entire field](../reviews/repros/alpha-workers/ownership/generic-pattern.fa). A pool alternative does not discharge the requirement on the item. In [a pattern with a missing field](../reviews/repros/alpha-workers/ownership/generic-pattern-default.fa) the only possible value comes from the integer default. It prints `true` on Bun, Node and native O0 and O3. Collecting every parameter of the field type at `ed79f5d89` incorrectly rejects it.

Select the actual fields, indices and remaining elements in nested patterns. Include only feasible defaults and values that can be present. Check ignored fields, rest, loops, deferred parameter defaults and borrowed bindings. Preserve consumed owners, resource boundaries and earlier refusals.
