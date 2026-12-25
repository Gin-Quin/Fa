---
status: done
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

## Result

The [checker](../checker.md#8-level-3) follows each reference through fields, items, table keys, slices, optional payloads and narrower types.

| Acceptance | Programs |
| --- | --- |
| Places and paths | [Payload](../../conformance/level-3/references/payload.fa) · [map value](../../conformance/level-3/references/map.fa) · [views](../../conformance/level-3/references/views.fa) · [namespace pattern](../../conformance/level-3/references/namespace-pattern.fa) |
| `mutable use` and `reuse` | [Loop](../../conformance/level-3/references/reuse-loop.fa) · [change of projection](../../conformance/level-3/references/projections.fa) · [optional reference](../../conformance/level-3/references/optional-reuse.fa) · [patterns](../../conformance/level-3/references/array-pattern.fa) |
| Returned references | [Forwarded](../../conformance/level-3/references/forwarded.fa) · [owner in a field](../../conformance/level-3/references/returned-field.fa) · [lifetime of a temporary](../../packages/checker/tests/cases/references/returned-lifetime.fa) |
| Owners across files | [Re-exported function](../../conformance/modules/level-3/owner/main.fa) · [changed owner path](../../packages/driver/tests/ownership.rs) |
