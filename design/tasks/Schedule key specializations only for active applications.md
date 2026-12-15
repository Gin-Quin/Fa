---
status: todo
priority: P1
milestone: alpha
area: Analyzer
depends-on: ["[[Recheck declarations and bindings in specialized key loops]]"]
tags: [analyzer, generics, checks, diagnostics]
---

# Schedule key specializations only for active applications

An [empty outer loop](../reviews/repros/alpha-keys/nested.fa) must not check the inner body just because the inner set contains a key. At `1a904fba1` the standalone checker reports `TF011` with `E-TYPE-1`. Applying both sets should give that error. Either empty set should suppress it.

A [call in an unapplied outer loop](../reviews/repros/alpha-keys/inactive.fa) must not request a real specialization either. On wasm the original program runs and prints `done`, but making target diagnostics visible without fixing scheduling yields `TF011` with `CONC010`. Empty callers show the same regression for imported functions. An inactive request can also steal the location from the first real caller.

Follow [concrete key applications](../../documentation/types/fields.md#implementation-details) across nested loops, helpers and imports. Publish requests only for real visits. Preserve deterministic first callers, empty and discarded arms, repeated applications, changed imports, interface reuse and termination on recursive calls.

Keep the sets from the same call together. In the empty-outer example add a second application with outer `{ y }` and inner `{}`. Neither call reaches the inner body. A third application with outer `{ y }` and inner `{ x }` should produce one error citing the third call. On `1a904fba1` the standalone checker reports it against the first call even before adding the third. Check both local and imported chains with and without a real request and preserve the original grouping through reuse.
