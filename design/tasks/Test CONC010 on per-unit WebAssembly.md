---
status: backlog
priority: Non classée
milestone: beta
area: WebAssembly
tags:
  - webassembly
  - tests
  - checks
---

# Test CONC010 on per-unit WebAssembly

**CONC010 on the per-unit wasm path: the test.** `fa run --target=wasm` refuses the blocking `sleep` as `fa build --target=wasm` does (rechecked on `main`, 2026-12-06: `design/reviews/repros/js-followups-2/wasm-blocking-sleep-run.fa` is `CONC010`); add the `fa run` negative case if no test covers it yet.
