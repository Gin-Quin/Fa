---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, modules, concurrency, calls, values]
---

# Preserve blocking calls through stored JavaScript imports

[Store an imported function](../reviews/repros/alpha-bindings/stored-async/application/main.fa) that [yields](../reviews/repros/alpha-bindings/stored-async/library/options.fa). At `8cf0cddbc` both checker paths pass. Bun, Node and the web module print 1, `done`, 2. Native O0 and O3 print 1, 2, `done`. The same happens for a stored specialization.

The second call is [blocking](../../documentation/advanced/concurrency.md#calling-async-functions). Preserve the selected calling mode through a stored value, including aliases, conditional values, forwarded references and callbacks. Test first and subsequent uses with and without `await`, and the [target checks](Check%20blocking%20calls%20through%20async%20function%20values.md) where blocking is unavailable. Compare a [direct call](Select%20the%20blocking%20JavaScript%20entry%20for%20specialized%20imports.md).
