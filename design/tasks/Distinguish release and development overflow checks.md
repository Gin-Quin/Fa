---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, ir, cli]
ids: []
---

# Distinguish release and development overflow checks

Reconcile [the driver](../driver.md#3-not-yet) and [the overflow rules](../../documentation/values/numbers.md#overflow). The current build command keeps development checks. Define how the driver selects the arithmetic policy and how the IR expresses it.

## Acceptance

- Compare `fa run`, `fa test` when available and `fa build` on a possible overflow. Preserve the target-specific behavior of `Integer` on JavaScript.
- A certain overflow remains a compile error. Test that a proof derived under one policy stays valid under the other and that division, indexing and conversions retain their checks.

## Result

`4b409662f` · `ec379aba7`

The [driver tests](../../packages/driver/tests/overflow.rs) exercise the policy chosen for each command. A JavaScript number rounded in release mode cannot silently break an index, conversion or division proof.
