---
status: blocked
priority: P1
milestone: alpha
area: Native
tags: [native, modules, unions, ownership, incremental, tests]
---

# Keep native union destructors in package builds

Build the [entry](../reviews/repros/alpha-drops/union-module/application/main.fa) with its [resource](../reviews/repros/alpha-drops/union-module/application/play.foreign.fa) from the [package directory](../reviews/repros/alpha-drops/union-module/package.fa). Compare `FA_PIPELINE=0 fa build . --target=native -O0` and `FA_PIPELINE=1 fa build . --target=native -O0`. Repeat at O3. Both analysis paths accept the package.

On `723e1a46f`, the first build succeeds and the program prints `{ code = 42 }` then `drop 42`. The parallel build fails because `fa.application/play.foreign.Token.destroy` is declared but not defined. This happens in either build order. The equivalent single foreign file works.

Keep [destructors](../../documentation/advanced/memory-management.md#lifetimes-and-destruction) reachable through every live alternative when compiling separate units. Verify an inline and aliased union, an array or pool of the union and an enclosing record. The single resource, optional resource and homogeneous collections already work. Require one destruction in all cases. Repeat a clean build, a reused build and an edit to the destructor followed by undo.
