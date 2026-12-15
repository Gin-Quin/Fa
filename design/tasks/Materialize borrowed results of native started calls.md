---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Reject reference results in async function types]]", "[[Reject moves from borrowed results of started calls]]"]
tags: [tasks, native, references, ownership, concurrency]
---

# Materialize borrowed results of native started calls

[Start a call returning a reference into its input](../reviews/repros/alpha-collection/start-reference-value.fa). The stored function on native O0 and O3 at `ccb851328` prints `one`, but changing the callee to the direct declaration `first` fails during lowering. The first dispatch trial also loses the working stored case. Require the joined value to remain usable with both forms. Keep pre-turn cancellation, ordinary calls, parameter lifetimes and error results intact. Do not retain eager execution for reference results.

A [started call](../../documentation/advanced/concurrency.md#tasks) produces a task containing the data value. If the synchronous function [returns a reference](../../documentation/advanced/owned-references.md#returning-a-reference), read the value while the owner is live. Keep the owner available until the read finishes. Never read a payload on failure. Preserve the reference behavior of ordinary calls.

In an async entry, compare String and Integer, named and immediate waits, full and empty arrays and cancellation before the body runs. On the direct call at `ccb851328` both optimization levels fail to build all twelve starts, including the four immediate waits. Ordinary calls succeed. Require `one` or 42 on success, the typed error only at join on failure and no body on pre-turn cancellation. Cover blocking calls, supplied and defaulted owners, repeated calls, discarded outcomes, mutable data and cleanup after use. Preserve existing stored successes until [function value scheduling](Schedule%20starts%20through%20plain%20native%20function%20values.md) covers the stored path. Compare [JavaScript](Materialize%20borrowed%20results%20of%20JavaScript%20started%20calls.md).
