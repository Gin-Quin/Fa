---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, checks, flow, errors, concurrency]
---

# Keep the caller reachable after starting a Never body

[Start a function whose body never returns a value](../reviews/repros/alpha-bindings/never.fa). Both package checks at `8cf0cddbc` mark the continuation unreachable with `W-DO-2` and miss `E-ERR-3` on line 9. This happens with an ordinary constant default.

[Creation returns a Task](../../documentation/advanced/concurrency.md#tasks). Keep the caller reachable after successful creation, including a detached start and an explicit input. Preserve exits during receiver or argument evaluation and the effects of a plain call or a wait that never returns normally. Check grouped starts, handler paths and cancellation.
