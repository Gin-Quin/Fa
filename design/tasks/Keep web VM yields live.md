---
status: backlog
priority: Non classée
milestone: alpha
area: JavaScript
tags:
  - javascript
  - concurrency
---

# Keep web VM yields live

**Web VM yield liveness.** Repeated `Task.yield()` uses MessageChannel ports that keep the Node web sandbox alive after main finishes. Give those host ports a correct lifecycle without losing pending messages; repro: `design/reviews/repros/inline-array/web-yield-liveness.fa`. Browser scheduling semantics remain unchanged.

On `1a904fba1`, build the program with `fa build --target=web --minify=true` and run the emitted `main.js` with [the web runner](../../packages/cli/tests/programs/web-runner.mjs) under Node with `--experimental-vm-modules`. It prints `done` and remains alive. The same build with `--minify=false` prints `done` and exits with status 0. Check both cases and keep pending messages live until delivery.
