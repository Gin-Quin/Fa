---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, diagnostics, modules, incremental, tests]
depends-on: ["[[Restore evicted source trees before rechecking readers]]"]
---

# Refresh program diagnostics after a module edit

Use the first two files of [the initializer cycle](../../packages/analyzer/tests/cases/modules/initializers.fa) in `application/`. Begin with `export = 37` in `b.fa` and `export function = () => console.log(a)` in `main.fa`. Analyze the package. Replace the body of `b.fa` with `export = a - 1`, then undo. At each change update the resolver, call [Session::update](../../packages/analyzer/src/program.rs) for `application/b`, analyze the package again on the same session and repeat unchanged.

Expect no errors, then one `MOD007` on each value, then no errors. On `a5756760d` after undo the sequential session retains `MOD007` on `a.fa`, including on the unchanged repeat. Fresh sessions and the parallel pipeline with the previous report and the changed file agree on the clean result. Starting with the cycle and removing it also passes in this example.

Recompute contributions from the current program when a module is reused. Keep local diagnostics, including local cycle errors, sorted and deduplicated. Compare the full reports, locations and initialization order with clean runs in both directions. Check repeated assembly and tree eviction. Keep [specialization](Retain%20program%20diagnostics%20after%20key%20specialization.md) separate.

Also check an invalid entry signature. Removing the entry selection must retire the previous report’s `MOD015`. Reassembling the same invalid entry after its tree has been evicted must keep the current error. Compare program and file diagnostics independently in both directions.

With asynchronous mode explicitly disabled, configure the program before reassembling it. Keep the warning `WCONC001` when the entry starts a task and the error `CONC010` when a wait requires asynchronous execution on the selected target. A program that starts work and awaits `sleep(1)` on web and wasm has both messages. Repeated assembly with live trees keeps both on `5e54b9bd3`, but evicting the entry tree loses them. Preserve the configured mode, its explanation and the diagnostic order without duplication.
