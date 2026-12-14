---
status: backlog
priority: Non classée
area: WebAssembly
tags:
  - webassembly
  - concurrency
---

# Support WebAssembly worker threads

**Wasm threads for workers.** Workers and worker pools are refused on wasm (`CONC010`, `has_workers`) until wasm threads are implemented (decision of the lead, 2026-11-17); implement them (shared memory, flat values only, as the concurrency page describes), then enable `has_workers("wasm")` and remove the `optional-worker-calls.fa` wasm entry.

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
