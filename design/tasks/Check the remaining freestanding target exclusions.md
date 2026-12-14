---
status: backlog
priority: Non classée
milestone: beta
area: Native
tags:
  - native
  - checks
  - strings
ids:
- WP15
---

# Check the remaining freestanding target exclusions

Check JSON, float output without libc and stack overflow behavior on freestanding targets. Reduce the ratchet to intentional `AN004` target refusals. BigInt runs without libc. The historical `conversions.fa` refusal is float formatting.
