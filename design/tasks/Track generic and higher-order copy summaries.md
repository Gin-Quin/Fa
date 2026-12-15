---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - generics
  - concurrency
  - references
  - ownership
ids:
- O9
depends-on:
  - "[[Check defaulted owner arguments in inferred constructions]]"
  - "[[Decide copy enforcement for generic copy conditions]]"
  - "[[Refresh generic union payloads after declaration changes]]"
  - "[[Publish portable callable facts]]"
---

# Track generic and higher-order copy summaries

**O9 — Generic and higher-order copy summaries/captures.**
Complete P copying finish on 6–8; fold R worker-transfer discriminator only in its later transfer slice. ([§3.4, slice 9](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Explicit copy / §Closures; generics §Copy conditions; arrays §Slicing and copying; destructuring §Rest. Callback parameters always borrow: reject the WIP arity-based copy gate; apply stores in slice/filter/map/spread/rest/from/toArray/set algebra to structures.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

Compare imported bare return, forwarding and explicit clone with array and task arguments. Include concrete function values, inferred lambdas and escaping captures. A copied input to a filter is distinct from a retained source. A borrowed row returned from a map differs from an explicitly copied row. Check `some` as a read-only control. A unique payload nested in `Maybe<Task<Integer>>` still prohibits copying the enclosing value.
