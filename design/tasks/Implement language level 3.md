---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, levels, level-3, ownership, references, effects]
ids: []
depends-on:
  - "[[Require explicit module paths]]"
  - "[[Represent ownership and cleanup in the IR]]"
  - "[[Resolve places and borrowed references]]"
  - "[[Lower references with their owners]]"
  - "[[Analyze copies and moves in the IR]]"
  - "[[Check mutation and invalidation effects]]"
  - "[[Run destructors on each scope exit]]"
  - "[[Support recursive owned types]]"
  - "[[Check required and provided values]]"
  - "[[Preserve contracts across mutations]]"
  - "[[Review level 3 diagnostics and implementation notes]]"
---

# Implement language level 3

Analyze ownership in the [IR](../intermediate-representation.md#6-what-the-later-levels-add). Cover copies, moves, references, destructors and effects.

The [incremental design](Define%20incremental%20compilation%20boundaries.md) and [migration to explicit module paths](Require%20explicit%20module%20paths.md) are complete. Use the [module interface](../incremental-compilation.md#what-crosses-a-module-boundary) for facts a caller needs. The driver continues to build from scratch through level 4.

## Progress

The [IR instructions](Represent%20ownership%20and%20cleanup%20in%20the%20IR.md) are implemented. The [current checker work](Resolve%20places%20and%20borrowed%20references.md) runs [local references and explicit copies](../../conformance/level-3/) through both engines. Next come the remaining place forms and owner paths across calls. Automatic transfer and cleanup decisions still belong to the ownership analysis.

## Work by area

Use `just tasks list --tag level-3 --status todo` for ready work. Each note lists its direct prerequisites.

| Area | Tasks |
| --- | --- |
| Representation | [IR and cleanup](Represent%20ownership%20and%20cleanup%20in%20the%20IR.md) · [places and references](Resolve%20places%20and%20borrowed%20references.md) · [lowering references](Lower%20references%20with%20their%20owners.md) |
| Ownership | [Copies and moves](Analyze%20copies%20and%20moves%20in%20the%20IR.md) · [destruction](Run%20destructors%20on%20each%20scope%20exit.md) · [recursive types](Support%20recursive%20owned%20types.md) |
| Calls | [Effects and invalidation](Check%20mutation%20and%20invalidation%20effects.md) · [requirements](Check%20required%20and%20provided%20values.md) · [contracts after mutation](Preserve%20contracts%20across%20mutations.md) |
| Verification | [Diagnostics and implementation notes](Review%20level%203%20diagnostics%20and%20implementation%20notes.md) |

## Acceptance

Use the [reference rules](../../documentation/advanced/reference-checking.md) to check which facts survive a call. Exercise destruction on return, failure and loop exits.

In a multi-file case, change only an exported effect or returned owner path. Show how the unchanged caller's diagnostics follow that change through an alias or stored function.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them. Compare the reference interpreter with both JavaScript styles. [Native execution](Implement%20language%20level%204.md) follows at level 4.
