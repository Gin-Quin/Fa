---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Avoid unavailable blocking imports in awaited web callbacks]]"]
tags:
  - javascript
  - modules
  - concurrency
  - ownership
  - calls
  - tasks
---

# Release imported async function arguments on time

**On JavaScript, a task started through the value of another file's async function destroys its arguments late.**
`await launch(shown, 10)` with `shown` exported by another file and `launch` running `start run(Resource { value = … })`: Bun destroys each argument once, but when the task's promise resolves, after the other tasks of the turn (`shown 10`, `local 11`, `drop 11`, `shown 12`, `launched 10`, `drop 10`, `drop 12`); natively right after each task's print. The value of an imported async function is its promise export (`faPromise`), which has no `$async`: `async_function_value` (`codegen-js` `generate/tasks.rs`) knows this file's instances only, so `faStartValue` runs it through `faStartCall` and `faEnd` destroys. Give the value its imported async instance (`name$async`), marked `faTakes` like the others. Program: `design/reviews/repros/js-detached-arguments/review-3/two-files/main.fa`.

The [two-file example](../reviews/repros/js-detached-arguments/review-3/two-files/main.fa) still gives this order on Bun, Node and both web builds executed with Node at `8cf0cddbc`. Native O0 and O3 print `shown 10`, `drop 10`, `local 11`, `drop 11`, `shown 12`, `drop 12`, `launched 10`. Check that forming a callable from an import retains all its available entries and its argument ownership across binding and forwarding.

[Store an imported function](../reviews/repros/alpha-bindings/stored-async/application/main.fa) that [yields](../reviews/repros/alpha-bindings/stored-async/library/options.fa). At `8cf0cddbc` both checker paths pass. Bun, Node and the web module print 1, `done`, 2. Native O0 and O3 print 1, 2, `done`. The same happens for a stored specialization.

The second call is [blocking](../../documentation/advanced/concurrency.md#calling-async-functions). Preserve the selected calling mode through a stored value, including aliases, conditional values, forwarded references and callbacks. Test first and subsequent uses with and without `await`, and the [target checks](Check%20blocking%20calls%20through%20async%20function%20values.md) where blocking is unavailable. Compare a [direct call](Select%20the%20blocking%20JavaScript%20entry%20for%20specialized%20imports.md).
