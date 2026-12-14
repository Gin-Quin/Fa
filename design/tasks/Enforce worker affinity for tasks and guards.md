---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - concurrency
  - ownership
ids:
- O37
---

# Enforce worker affinity for tasks and guards

**O37 — Worker affinity of tasks and guards (from R).**
A `Task` or a `Guard` must not cross into a worker, directly or hidden: (a) one affinity query over owned and shared payloads (`Mutex<Task>` included), refused at worker constructors, methods and pool state/submit, with `Mutex<Integer>` positive twins; (b) the fact carried through factories, fields, aliases and imports to worker ingress; (c) worker-method and submitted-work results (R's `BadResult.worker.fa`, a returned `Guard`). Exclusive transfer at a worker argument is O32c. References: R `provenance.rs::value_affinity`, `consume_worker_argument`; triage of R, tasks 1–4.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)
