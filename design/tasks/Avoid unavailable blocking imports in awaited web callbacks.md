---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, modules, concurrency, calls, targets]
---

# Avoid unavailable blocking imports in awaited web callbacks

[Await a local function through a value](../reviews/repros/alpha-bindings/timer-value/application/main.fa). Its [imported helper waits on a timer](../reviews/repros/alpha-bindings/timer-value/library/options.fa). Both package checks and the web build succeed at `8cf0cddbc`. Executing the generated module in Node fails at import time because the caller requests a missing synchronous export. Bun, Node and native O0 and O3 print 1 then `done`.

Keep the awaited path executable without requiring a [blocking operation unavailable on that target](../../documentation/advanced/concurrency.md#blocking-calls-and-targets). Check named wrappers, lambdas, inferred and explicit type arguments, stored callbacks, deferred work, ready results and yielding functions. Keep actual unsupported blocking calls diagnosed. Run both readable and minified web builds, including through the module loader.
