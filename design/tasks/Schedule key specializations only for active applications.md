---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, generics, checks, diagnostics]
---

# Schedule key specializations only for active applications

An [empty outer loop](../reviews/repros/alpha-keys/nested.fa) must not check the inner body just because the inner set contains a key. At `1a904fba1` both check pipelines report `TF011` with `E-TYPE-1`. Applying both sets should give that error. Either empty set should suppress it.

A [call in an unapplied outer loop](../reviews/repros/alpha-keys/inactive.fa) must not request a real specialization either. On wasm the original program runs and prints `done`, but making target diagnostics visible without fixing scheduling yields `TF011` with `CONC010`. Empty callers show the same regression for imported functions. An inactive request can also steal the location from the first real caller.

Follow [concrete key applications](../../documentation/types/fields.md#implementation-details) across nested loops, helpers and imports. Publish requests only for real visits. Preserve deterministic first callers, empty and discarded arms, repeated applications, changed imports, interface reuse and termination on recursive calls.
