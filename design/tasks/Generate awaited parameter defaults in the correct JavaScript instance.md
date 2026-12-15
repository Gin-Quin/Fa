---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
depends-on: ["[[Preserve omitted optional arguments across JavaScript imports]]"]
tags: [javascript, calls, parameters, concurrency, errors]
---

# Generate awaited parameter defaults in the correct JavaScript instance

[Await a function whose parameter default yields](../reviews/repros/alpha-collection/await-default.fa). Both analysis paths at `8cf0cddbc` accept it. The Bun, Node and web builds put `await` in a JavaScript parameter initializer and fail to build. Passing the first or both arguments still fails. Native O0 and O3 print `before, other, after, caught, done`. With a successful default the call instead prints `body 41 42` between `after` and `done`.

Generate [default bindings](../../documentation/functions/defining-functions.md#parameters) with the called instance. In an ordinary awaited call the default can yield to another ready task. In a plain blocking call the same program prints `before, after, caught, done, other`. With the first argument supplied as 7 require `body 7 8` and no default effects from the first parameter. Check a second supplied argument, explicit absence, a nonwaiting default, field fallbacks, imported declarations and cleanup after failure. Keep [binding at task creation](Evaluate%20omitted%20defaults%20at%20start%20time%20on%20JavaScript.md) separate.

With an imported declaration, omit an optional first input and supply a later one by name. A default that loads 41 and yields must run before the body prints `41 8`. An explicit `none` must skip the load. Compare the [ordinary synchronous import](Preserve%20omitted%20optional%20arguments%20across%20JavaScript%20imports.md).

[Await a call that selects a fallback inside an object pattern](../reviews/repros/alpha-bindings/pattern-wait/application/main.fa). At `8cf0cddbc` both checker paths pass. Bun, Node and the web module print 42, `done`, 1. Native O0 and O3 give the required 1, 42, `done`. The [imported helper](../reviews/repros/alpha-bindings/pattern-wait/library/options.fa) must complete before the binding supplies 42. A present field of 3 skips it and prints 3 then `done`.
