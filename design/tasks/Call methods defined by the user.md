---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-2, methods, types]
ids: []
---

# Call methods defined by the user

## Acceptance

Resolve methods at the declared receiver, evaluate it once and check parameters and contracts. Cover object, enumeration and named union members and private access. Leave declared mutation effects to level 3.

## Result

`39f3b489a` · `38f22fa5f` · `ceccc08ab` · `4438550ad` · `16e837e0e`

[Method examples](../../conformance/level-2/methods) cover receiver evaluation, contracts and dispatch on objects, enumerations and tagged unions. The [checker cases](../../packages/checker/tests/cases/methods) cover private access and invalid receivers. Declared mutation effects belong to level 3.
