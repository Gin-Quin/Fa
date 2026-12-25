---
status: done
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

## Result

A requirement is matched by type and becomes a [borrowed parameter](../checker.md#requirements) of the function. The engines need no other mechanism.

- [Nested providers](../../conformance/level-3/requirements/scope.fa) hide the outer one until the end of their scope.
- Requirements cross [files](../../conformance/modules/level-3/requirements/main.fa), [stored functions](../../conformance/level-3/requirements/stored.fa) and [callbacks](../../conformance/level-3/requirements/callbacks.fa).
- A [changed requirement](../../packages/checker/tests/cases/requirements/mutation.fa) needs a mutable provider. A [missing one](../../packages/checker/tests/cases/requirements/missing.fa) is refused at the call or at the entry.
