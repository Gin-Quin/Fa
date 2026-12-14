---
status: backlog
priority: Non classée
area: Native
tags:
  - native
  - checks
ids:
- WP15
---

# Check freestanding float output without libc

Check float output without libc on freestanding targets. Reduce the ratchet to intentional AN004 target refusals. BigInt runs without libc. The historical `conversions.fa` refusal is float formatting.

[3. Completeness](../todo.md#3.%20Completeness)
