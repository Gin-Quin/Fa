---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Check blocking calls through async function values]]", "[[Check blocking operations in the configured execution mode]]", "[[Check blocking requirements only for selected parameter defaults]]"]
tags: [tasks, concurrency, checks, parameters, incremental]
---

# Require explicit arguments for suspending defaults on started calls

[Start a function whose default yields](../reviews/repros/alpha-collection/start-default-wait.fa). At `8cf0cddbc` both package checks accept the omitted input with a named task, cancellation, an immediate wait and a detached start. Adding an awaited helper between the default and the yielding call gives the same result.

Apply the [explicit wait rule](../decisions.md#make-waits-in-started-call-arguments-explicit) to each selected binding. Point to the missing input and explain where to write the wait. Keep `start show(42)` and `start show(await load())` valid. A wait only in the body must not change creation. Preserve [ordinary calls](Generate%20awaited%20parameter%20defaults%20in%20the%20correct%20JavaScript%20instance.md), explicit blocking execution and existing diagnostics for a callable with no available default.

Check dependent defaults, pattern fallbacks, supplied values including explicit absence, imported and generic helpers, targets with different blocking capabilities and function values. Move a wait between binding and body on edit, then undo. Compare fresh and incremental diagnostics. Document the two placements of the wait in [task creation](../../documentation/advanced/concurrency.md#tasks).

Report a single error at the start, naming the selected bindings that can suspend in declaration order. Explain how to supply the value explicitly or defer the wait to the task body. Keep a proved ready helper valid. Do not lose existing argument, target or error propagation diagnostics. Distinguish an enclosing wait for the task result from binding its arguments.
