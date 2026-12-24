---
status: todo
priority: P1
milestone: alpha
area: Checker
tags: [checker, level-3, references, ownership]
ids: []
depends-on:
  - "[[Define incremental compilation boundaries]]"
---

# Resolve places and borrowed references

## Acceptance

- Resolve [places and paths](../../documentation/advanced/reference-checking.md#places-and-paths) through fields, indices and conditional payloads. Distinguish `use` on a place from an existing [namespace alias](Resolve%20namespace%20members%20and%20aliases.md).
- Check `mutable use`, `reuse`, optional references, iteration and destructuring. Cover [returned references](../../documentation/advanced/owned-references.md#returning-a-reference), owner paths and attempts to outlive the owner.
- Express an exported owner path relative to the receiver, a parameter position or a [module declaration](../incremental-compilation.md#identity-across-edits). Preserve it through a re-export and substitute the caller's place.
