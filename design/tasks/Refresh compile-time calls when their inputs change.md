---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, comptime, modules, checks, wasm]
---

# Refresh compile-time calls when their inputs change

[This package](../reviews/repros/alpha-target/forwarded/) targets Bun and wasm. A [static](../reviews/repros/alpha-target/forwarded/library/relay.fa) evaluates a [forwarder](../reviews/repros/alpha-target/forwarded/library/bridge0.fa) that calls a [target reader](../reviews/repros/alpha-target/forwarded/library/platform.fa). On `1a904fba1` the default `fa check` accepts it. The sequential check and the wasm build correctly report `CONC010` at the [worker creation](../reviews/repros/alpha-target/forwarded/library/show.fa). Calling the target reader directly gives the error in both pipelines. Adding one to five forwarders loses it.

An unchanged function signature cannot establish the validity of a compile-time result. Track the inputs read by the computation, including bodies reached through other modules. Editing a function from returning `"native"` to returning `"wasm"` without changing its type must also refresh the consuming static. Test target changes with and without source edits, both directions, and a valid worker restricted to native. Compare diagnostics, static values and interfaces against a clean analysis. Keep ordinary runtime consumers reusable when their inputs are unchanged.

The input can sit in an import cycle. In [this package](../reviews/repros/alpha-cycles/guard/) a [compile-time condition](../reviews/repros/alpha-cycles/guard/library/facade.fa) calls [left](../reviews/repros/alpha-cycles/guard/library/left.fa), which calls [right](../reviews/repros/alpha-cycles/guard/library/right.fa). Change `enabled` in `right.fa` to return `true`. On `a0bf80994` a fresh analysis reports `MEM003` in `main.fa` on both paths. `Session::update` and the pipeline with the previous report stay clean, with one and three workers.
