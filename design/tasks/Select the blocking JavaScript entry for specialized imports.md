---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
depends-on: ["[[Avoid unavailable blocking imports in awaited web callbacks]]"]
tags: [javascript, calls, parameters, generics, concurrency, modules]
---

# Select the blocking JavaScript entry for specialized imports

[Call an imported async function three times](../reviews/repros/alpha-bindings/async-import/application/main.fa), with [every input supplied](../reviews/repros/alpha-bindings/async-import/library/options.fa). At `8cf0cddbc` both checker paths pass. Bun and Node print `3 8`, `5 8`, `done`, `3 7`. Native O0 and O3 print the last pair before `done`. Letting the compiler infer the same type gives the correct order everywhere.

A [plain async call](../../documentation/advanced/concurrency.md#calling-async-functions) must finish before the next statement. Preserve that choice and the matching parameter representation for explicit and inferred specializations. Cover renamed and qualified imports, values and references, plain and awaited calls, simple and grouped callees, true function values and calls returning functions. Track [grouped native calls](Lower%20grouped%20generic%20calls%20on%20native%20targets.md) separately.

All 24 fully supplied programs passed on Bun and Node in the first trial. It corrected output order in 12, restored one build and preserved 11 passing controls. It also exposed [a missing web export](Avoid%20unavailable%20blocking%20imports%20in%20awaited%20web%20callbacks.md) on two new paths. Change the wrapped call to `await again<Integer>(value)` and repeat with a lambda. Require 1 then `done` even on web.
