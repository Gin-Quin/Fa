---
status: todo
priority: P1
milestone: alpha
area: Native
tags: [native, modules, generics, tests]
---

# Share native module storage with generic specializations

With `FA_PIPELINE=1`, [a generic function reading a module value](../reviews/repros/alpha-defaults/generic-simple/) prints `init` then 0 on native. Require `init` then 37, as on Bun and native with `FA_PIPELINE=0`. The split executable has two local symbols for `fa.application/make.foreign.offset`. Initialization stores in one and the specialization loads from the other. Check the [publication of globals](../../packages/codegen-llvm/src/lower/units.rs#L457) and make the specialization refer to the defining unit's storage.

Check the same read in [an explicit field](../reviews/repros/alpha-defaults/generic-given/), [a default](../reviews/repros/alpha-defaults/cross-factory-generic/) and [a helper call](../reviews/repros/alpha-defaults/generic-call/). Require one initialization and `{ label = "ok", item = 37 }` in both modes.
