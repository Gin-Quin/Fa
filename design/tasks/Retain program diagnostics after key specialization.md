---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, diagnostics, generics, cli]
---

# Retain program diagnostics after key specialization

In [this package](../reviews/repros/alpha-keys/entry/application/main.fa), the entry takes one `Integer`. On `1a904fba1`, `FA_PIPELINE=0 fa check .` reports `MOD015`. With `FA_PIPELINE=1` it succeeds, and `fa build . --target=bun` also emits output despite the invalid signature. Native builds detect the error in both modes.

Preserve program-level checks when [the pipeline](../../packages/analyzer/src/pipeline.rs) replaces diagnostics of a unit after key specialization. Check entry errors and other program diagnostics together with errors inside applications, correcting the signature, removing the application, unchanged interfaces and incremental reuse. Match the clean sequential result without stale or duplicate messages.
