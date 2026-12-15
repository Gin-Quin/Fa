---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Materialize borrowed results of native started calls]]"]
tags: [tasks, native, concurrency, closures, cancellation]
---

# Schedule starts through plain native function values

[Start a synchronous function parameter and cancel its task before the first turn](../reviews/repros/alpha-collection/start-plain-value.fa). Native O0 and O3 at `8cf0cddbc` print `entry, body, bound, cancelled, other`. Bun and Node omit `body`. With cancellation removed, native runs the body before `bound` and `other`. The same happens with a local typed function value.

A [started call](../../documentation/advanced/concurrency.md#tasks) must bind its inputs first and give the body its own turn. Without cancellation require `entry, bound, other, body`. With cancellation require no body, allowing either order for `cancelled` and `other`. Check the direct declaration and an async-typed parameter as controls. An ordinary call prints `entry, body, other`. Cover captured values, owned arguments, write-back, detached and blocking calls. Preserve the separate [immediate wait rules](Preserve%20ready%20order%20for%20immediately%20awaited%20starts.md).

Keep [borrowed results](Materialize%20borrowed%20results%20of%20native%20started%20calls.md) usable after the join. Starting through a stored function must defer body errors to the join, even when the result type names a parameter. Check a missing array element with and without cancellation and a blocking call.
