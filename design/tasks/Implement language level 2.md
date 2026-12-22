---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, levels, level-2, modules, generics, functions]
ids: []
depends-on:
  - "[[Implement language level 1]]"
  - "[[Resolve declarations across Fa files]]"
  - "[[Initialize module values in dependency order]]"
  - "[[Resolve namespace members and aliases]]"
  - "[[Run packages, scripts and tests]]"
  - "[[Check generic declarations and applications]]"
  - "[[Call methods defined by the user]]"
  - "[[Destructure values and patterns]]"
  - "[[Store and call functions and closures]]"
  - "[[Compose and partially apply functions]]"
  - "[[Call functions from collection operations]]"
  - "[[Implement maps and sets]]"
  - "[[Review level 2 diagnostics and implementation notes]]"
---

# Implement language level 2

**Completed on 22 December 2026** · [Verification at `6906fe8a5`](../journal.md#level-2-complete) · [Scope](../checker.md#7-level-2)

[Multi-file programs](../../conformance/modules/level-2/) run on the reference interpreter and on Bun in both JavaScript styles. The [scoreboard](../../conformance/modules/level-2/scoreboard/main.fa) initializes a map once, replaces a repeated key, filters its entries and formats the winning record through a method of a generic type and a partially applied function.

```sh
cargo run -p fa -- compiler interpret conformance/modules/level-2/scoreboard/main.fa
cargo run -p fa -- run conformance/modules/level-2/scoreboard/main.fa
```

## Implementation by feature

| Area | Task records |
| --- | --- |
| Modules | [Declarations across files](Resolve%20declarations%20across%20Fa%20files.md) · [initialization order](Initialize%20module%20values%20in%20dependency%20order.md) · [namespaces and aliases](Resolve%20namespace%20members%20and%20aliases.md) |
| Project commands | [Packages, workspaces, scripts and tests](Run%20packages%2C%20scripts%20and%20tests.md) |
| Types and bindings | [Generic declarations and applications](Check%20generic%20declarations%20and%20applications.md) · [methods](Call%20methods%20defined%20by%20the%20user.md) · [destructuring](Destructure%20values%20and%20patterns.md) |
| Function values | [Stored functions and closures](Store%20and%20call%20functions%20and%20closures.md) · [composition and partial application](Compose%20and%20partially%20apply%20functions.md) |
| Collections | [Callbacks](Call%20functions%20from%20collection%20operations.md) · [maps and sets](Implement%20maps%20and%20sets.md) |
| Review | [Diagnostics and implementation notes](Review%20level%202%20diagnostics%20and%20implementation%20notes.md) |

## Verification

- `34b0f6a38` checks the text form of the IR on both target layouts. The [contract](../../conformance/modules/level-2/contract), [missing export](../../conformance/modules/level-2/missing-export) and [initialization cycle](../../conformance/modules/level-2/cycle) cover the first three cases across file boundaries.
- [Stored contracts](../../conformance/level-2/stored-contract.fa), [variadic calls](../../conformance/level-2/console-spreads.fa), [array callbacks](../../conformance/level-2/array-callbacks.fa) and [membership](../../conformance/level-2/tables/membership.fa) have independent cases. [IR programs](../../conformance/ir/level-2/) exercise the engines directly.
- Run the [component checks](../compiler-architecture.md#tests-by-component) and `just test`. Use `just tasks list --tag level-2 --status done` for the complete task history.

The CLI targets Bun and resolves [sibling packages](../../documentation/architecture/dependencies.md#sibling-packages) in a workspace. [Level 3](Implement%20language%20level%203.md) adds ownership, references and effects. [Native execution](Implement%20language%20level%204.md) follows at level 4.
