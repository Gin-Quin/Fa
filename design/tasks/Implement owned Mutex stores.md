---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - concurrency
  - ownership
ids:
- O16
- O16b
depends-on:
  - "[[Remap global Sync payloads]]"
  - "[[Implement unique JavaScript resource and task ownership]]"
  - "[[Handle native resource ownership through projections]]"
---

# Implement owned Mutex stores

**O16 — Mutex stores and WorkerPool state contract.**
Port P concurrency sink/copyability hunks and tests; wire to 5/12/13 operations. ([§3.4, slice 16](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Worker pools; memory-management §Shared handles / §Unique values. Its WorkerPool half (O16a) is done: repeated state copies reject the Unique category, including default state, and publish generic copy constraints. The Mutex owned sink (O16b) remains (triage of P, task 2).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

[Replace a mutex while its guard and waiters still hold it](../../packages/codegen-llvm/tests/programs/lock-replacement-handoff.foreign.fa). On `885b257fa`, Bun and Node both print `third 42` and then `done`, omitting the native `drop 42` between them. The last guard must keep the original payload alive across the yield and release it exactly once at scope exit. This example already passes natively before the [receiver lifetime fix](Keep%20the%20selected%20native%20mutex%20alive%20across%20a%20reactive%20flush.md).

On `5fff5e1ba`, Bun and Node also omit the final drop without contention, on module exit and when an alias is the last owner. Clearing or overwriting `guard.value` drops 42 on both backends. After storing 7, only native drops 7 when the last mutex owner goes away.
