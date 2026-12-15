---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, closures, cancellation]
---

# Schedule starts through plain native function values

[Start a synchronous function parameter and cancel its task before the first turn](../reviews/repros/alpha-collection/start-plain-value.fa). Native O0 and O3 at `8cf0cddbc` print `entry, body, bound, cancelled, other`. Bun and Node omit `body`. With cancellation removed, native runs the body before `bound` and `other`. The same happens with a local typed function value.

A [started call](../../documentation/advanced/concurrency.md#tasks) must bind its inputs first and give the body its own turn. Without cancellation require `entry, bound, other, body`. With cancellation require no body, allowing either order for `cancelled` and `other`. Check the direct declaration and an async-typed parameter as controls. An ordinary call prints `entry, body, other`. Cover captured values, owned arguments, write-back, detached and blocking calls. Preserve the separate [immediate wait rules](Preserve%20ready%20order%20for%20immediately%20awaited%20starts.md).

[Start a call returning a reference into its input](../reviews/repros/alpha-collection/start-reference-value.fa). The stored function on native O0 and O3 at `ccb851328` prints `one`, but changing the callee to the direct declaration `first` fails during lowering. The first dispatch trial also loses the working stored case. Require the joined value to remain usable with both forms. Keep pre-turn cancellation, ordinary calls, parameter lifetimes and error results intact. Do not retain eager execution for reference results.
