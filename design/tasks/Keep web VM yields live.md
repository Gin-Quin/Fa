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

The [web runner](../../packages/cli/tests/programs/web-runner.mjs) needs to observe program completion even after minification. It inserts a callback by matching the exact text of the generated `faExit` declaration. That callback records the status and cleans up host ports, timers and workers. A changed function name can hide completion.

On `1a904fba1` build [`design/reviews/repros/inline-array/web-yield-liveness.fa`](../reviews/repros/inline-array/web-yield-liveness.fa) and [an entry returning 37 with no yields](../reviews/repros/alpha-web/status.fa) with `fa build --target=web`, both with `--minify=false` and with `--minify=true`. Pass the emitted `main.js` to the runner under Node with `--experimental-vm-modules`. All four print `done`. The unminified programs exit with 0 and 37. After minification the first hangs and the second exits with 0. Renaming only the function in the unminified yield program also causes a hang.

Observe the [actual status](../../packages/cli/tests/programs/targets.rs) once in both builds, independent of symbol names or formatting. Keep pending messages live until delivery and release host resources on completion. Include synchronous and async entries, standalone and package outputs, and void entries with no completion callback. Preserve browser behavior, including the absence of an exit status in the browser.
