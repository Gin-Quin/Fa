---
status: blocked
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-3, contracts, effects]
ids: []
depends-on:
  - "[[Check mutation and invalidation effects]]"
---

# Preserve contracts across mutations

## Acceptance

- Follow [a mutation through a call](../contracts.md#a-mutation-step-by-step). Capture `old` after binding arguments and defaults. Apply `new` guarantees on successful return.
- Keep facts about unaffected paths. Test writes through aliases, failing calls and joins. A new value guarantee cannot revive an invalidated reference.
