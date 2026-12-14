---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, generics, types, javascript, native]
---

# Analyze local functions in specialized key loops

The [valid local function](../reviews/repros/alpha-keys/local.fa) passes `fa check` at `1a904fba1` but the JavaScript generator lacks call metadata (`AN001`) and native lowering sees an unset type. It should print 1 and 12. The [wrong type](../reviews/repros/alpha-keys/local-type.fa) also passes both check pipelines. It should report `TF011` with `E-TYPE-1` as it does in a closure or directly in the loop. Moving a worker or pool creation into a called local function also loses the wasm diagnostic even when quiet checking leaves the diagnostic key available.

Analyze the nested function body for the concrete key even if a prior summary visited its declaration. Supply its types, resolved calls and diagnostics for the actual instance. Check repeated and different keys, called and uncalled functions, recursive bindings, imports and empty applications against the [key loop rules](../../documentation/types/fields.md#implementation-details).
