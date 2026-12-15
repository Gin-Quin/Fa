---
status: done
priority: P1
milestone: alpha
area: Tasks
tags:
  - native
  - concurrency
  - tasks
ids:
- '14'
---

# Investigate intermittent native worker deadlocks

Native: `async-worker-shared.fa` stopped once with "deadlock: every task waits" under heavy load; `analyzer/tests/cases/review/optional-worker-calls.fa` (multi-file, native) once in a full suite on 2026-12-06, then 3 passes alone.

Reproduced on `1a904fba1` with the [optional worker calls](../../packages/analyzer/tests/cases/review/optional-worker-calls.fa) extracted as a package and built with `fa build . --target=native -O0`. In 10,000 runs on four CPUs, 55 exited with code 101 after the two `none` lines, before `6` and `8`. All 2,000 runs on one CPU passed. The [shared worker fixture](../../packages/codegen-llvm/tests/programs/async-worker-shared.fa) printed `2000` and `600` in all 10,000 four-CPU runs. Preserve the diagnostic for a real deadlock.
