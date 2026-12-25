---
status: done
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

**Completed on 25 December 2026** · [Verification](../journal.md#level-3-complete) · [Scope](../checker.md#8-level-3)

The [programs of level 3](../../conformance/level-3/) and the [projects](../../conformance/modules/level-3/) run on the reference interpreter and on Bun in both JavaScript styles. The [cleanup project](../../conformance/modules/level-3/cleanup/main.fa) starts two resources in dependency order, replaces one from another file and closes the rest when the program ends.

```sh
cargo run -p fa -- compiler interpret conformance/modules/level-3/cleanup/main.fa
cargo run -p fa -- run conformance/modules/level-3/cleanup/main.fa
```

## Implementation by feature

| Area | Task records |
| --- | --- |
| Representation | [IR and cleanup](Represent%20ownership%20and%20cleanup%20in%20the%20IR.md) · [places and references](Resolve%20places%20and%20borrowed%20references.md) · [lowering references](Lower%20references%20with%20their%20owners.md) |
| Ownership | [Copies and moves](Analyze%20copies%20and%20moves%20in%20the%20IR.md) · [destruction](Run%20destructors%20on%20each%20scope%20exit.md) · [recursive types](Support%20recursive%20owned%20types.md) |
| Calls | [Effects and invalidation](Check%20mutation%20and%20invalidation%20effects.md) · [requirements](Check%20required%20and%20provided%20values.md) · [contracts after mutation](Preserve%20contracts%20across%20mutations.md) |
| Review | [Diagnostics and implementation notes](Review%20level%203%20diagnostics%20and%20implementation%20notes.md) |

## Verification

- Destruction runs on [return and jumps](../../conformance/level-3/destroy/early.foreign.fa), [failure](../../conformance/level-3/destroy/errors.foreign.fa) and [each round of a loop](../../conformance/level-3/destroy/loops.foreign.fa).
- The driver [changes only an exported effect](../../packages/driver/tests/ownership.rs), then only the owner of a returned reference. The diagnostics of the unchanged caller follow both through an alias and a stored function.
- Run the [component checks](../compiler-architecture.md#tests-by-component) and `just test`. Use `just tasks list --tag level-3 --status done` for the complete task history.

[Native execution](Implement%20language%20level%204.md) follows at level 4. It reads the same ownership decisions from the IR.
