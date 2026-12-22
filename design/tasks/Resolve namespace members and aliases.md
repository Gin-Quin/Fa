---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-2, modules, namespaces]
ids: []
---

# Resolve namespace members and aliases

## Acceptance

Resolve explicit and nested namespaces, private members, exported types, aliases and re-exports. Apply the documented lookup order and check shadowed names.

## Result

`9c9f253d3` · `9bbc6f825` · `4389fb222` · `03592f838`

[File and namespace lookup](../../packages/checker/src/modules/paths.rs) preserves the identity of an export through nested aliases and re-exports. [Scope examples](../../conformance/level-2/modules) cover generic aliases, forward references and shadowing. [Multi-file cases](../../conformance/modules/level-2) exercise private members, ambiguous names and sibling lookup.
