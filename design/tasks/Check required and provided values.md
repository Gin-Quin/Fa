---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-3, effects, references, functions]
ids: []
depends-on:
  - "[[Lower references with their owners]]"
  - "[[Check mutation and invalidation effects]]"
---

# Check required and provided values

## Acceptance

- Match [`requires` and `provide`](../../documentation/advanced/requirements.md) by type. Check scope, replacement and propagation across calls, module boundaries and function values.
- Preserve the provider's lifetime and mutation permissions. Exercise a nested provider and restoration of the previous binding, and reject a missing requirement.
