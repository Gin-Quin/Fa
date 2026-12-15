---
status: blocked
depends-on: ["[[Check blocking calls through async function values]]", "[[Check blocking requirements only for selected parameter defaults]]"]
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, modules, concurrency, calls, targets]
---

# Avoid unavailable blocking imports in awaited web callbacks

[Await a local function through a value](../reviews/repros/alpha-bindings/timer-value/application/main.fa). Its [imported helper waits on a timer](../reviews/repros/alpha-bindings/timer-value/library/options.fa). Both package checks and the web build succeed at `8cf0cddbc`. Executing the generated module in Node fails at import time because the caller requests a missing synchronous export. Bun, Node and native O0 and O3 print 1 then `done`.

Keep the awaited path executable without requiring a [blocking operation unavailable on that target](../../documentation/advanced/concurrency.md#blocking-calls-and-targets). Check named wrappers, lambdas, inferred and explicit type arguments, stored callbacks, deferred work, ready results and yielding functions. Keep actual unsupported blocking calls diagnosed. Run both readable and minified web builds, including through the module loader.

Check both the callable and the code that constructs it. A timer may be available only on the asynchronous path. A plain call with a supplied argument may still be legal when only a skipped default needs the timer. Cover a default on a pattern field, a closure returned by another function, a wrapper that only starts a task, a locally stored function and an unused declaration. Preserve argument ownership, hidden arguments and the order of deferred and blocking starts. Keep newly accepted calls together with engine support.

[Start a timer and return its task](../reviews/repros/alpha-bindings/timer-launch/application/main.fa) from an awaited wrapper. With the [inferred specialization](../reviews/repros/alpha-bindings/timer-launch/library/options.fa), both checks pass but the module fails to load at `8cf0cddbc`. Require `queued`, 1, `done`. With the explicit type argument `<Integer>` the program already works. Passing a wrapper to a function that never calls it must not require a blocking timer either.

In 107 additional packages, 80 passed both checks. Three of these failed to load on web. A private trial of [specialized dispatch](Select%20the%20blocking%20JavaScript%20entry%20for%20specialized%20imports.md) exposed 45 more missing exports in both web formats. The package checks were unchanged.
