---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - performance
ids:
- '7'
---

# Rerun checker acceptance on a quiet machine

**Quiet checker acceptance rerun.**
The [2026-11-17 paired audit](../../benchmarks/results/2026-11-17-check-speed.md) is complete; all timing verdicts are provisional because one-minute load was 15–38 on six cores. Run `check_speed.py --mode benchmark --report <new-quiet.json>` with L1<6; retain the first noisy series and controls, and rerun the three timeout programs. The <=1.20 gate is default-parallelism wall time. [Command and methodology](../../benchmarks/compiler/README.md).

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)
