---
status: done
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - memory
  - ownership
ids:
- O2
---

# Remap global Sync payloads

**O2 — Global Sync payload remap.** Port. ([§3.4, slice 2](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Shared handles / §Explicit copy (payload remapping).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

Verified on 2026-12-14 at `1a904fba1`. Commit `01500dff7` already remaps the payload in [the type merger](../../packages/analyzer/src/types/merge.rs). Its substitution test passed for Mutex, Guard, Channel, Worker and WorkerPool. The [pipeline test](../../packages/analyzer/src/pipeline/tests.rs) passed with one and two threads. The [cross-file factory](../../packages/analyzer/tests/cases/modules/generic-wire-capabilities.fa) printed `0` on Bun and native in the multi-file suite and in a separate native build.
