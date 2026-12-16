---
status: todo
priority: P3
milestone: beta
area: Tasks
tags: [tasks, concurrency, diagnostics, incremental, modules]
---

# Name the current call chain in a blocking error after an edit

[This package](../reviews/repros/alpha-cycles/reason/) calls an async function without `await` through a [facade](../reviews/repros/alpha-cycles/reason/library/facade.fa). The web target gets one `CONC010`, whose message names the chain `library.facade → left.run → right.first → left.wait → sleep`.

Change `run` in [left](../reviews/repros/alpha-cycles/reason/library/left.fa) to await `right.second()`. On `a0bf80994` a fresh analysis names `right.second` on both paths. `Session::update` and the pipeline with the previous report keep one error at the right place, but its message still names `right.first`. The blocking facts of the facade did not change and the chain is not part of its interface hash.

Rebuild the explanation from the current declarations when the diagnostic is reused. Do not add a recursive call chain to the hash. Compare the full message with a fresh analysis after the edit and after undo, with one and three workers.
