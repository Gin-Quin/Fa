---
status: todo
priority: P1
milestone: alpha
area: Checker
tags: [checker, level-3, references, ownership]
ids: []
depends-on:
  - "[[Require explicit module paths]]"
---

# Resolve places and borrowed references

## Acceptance

- Resolve [places and paths](../../documentation/advanced/reference-checking.md#places-and-paths) through fields, indices and conditional payloads. Distinguish `use` on a place from an existing [namespace alias](Resolve%20namespace%20members%20and%20aliases.md).
- Check `mutable use`, `reuse`, optional references, iteration and destructuring. Cover [returned references](../../documentation/advanced/owned-references.md#returning-a-reference), owner paths and attempts to outlive the owner.
- Express an exported owner path relative to the receiver, a parameter position or a [module declaration](../incremental-compilation.md#identity-across-edits). Preserve it through a re-export and substitute the caller's place.

## Progress

- [x] Resolve local places, fields, array indices, optional payloads and patterns separately from namespace aliases. Preserve the selected indices and the owner's write permission.
- [x] Track local `mutable use` and `reuse` along a fixed owner path through branches and loops. Snapshot earlier aliases. Check [typed array lookups](../../conformance/level-3/references/typed-lookup.fa) with `get` and `find`, clearing a reference, invalidation and redeclaration. See the [programs](../../conformance/level-3/references/) and [diagnostic cases](../../packages/checker/tests/cases/references/).
- [ ] Complete the other designations, including slices, table lookups, changes of projection and references across scopes. Finish index and key identity and full invalidation rules with the [effects work](Check%20mutation%20and%20invalidation%20effects.md).
- [ ] Check borrowed parameters and returned references. Follow the receiver, parameter or declaration as owner through re-exports, stored functions, generic applications and temporary lifetimes.
