---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-6, components]
ids: []
depends-on: ["[[Implement language level 6]]", "[[Build the items of a list with if and for]]"]
---

# Implement components

Implement [components](../../documentation/advanced/components.md) on the [reactivity of level 6](Implement%20language%20level%206.md).

## Before the work opened

- Revisit the [component design](../components.md) against the rebuilt pipeline. It was written for the previous compiler, and revised on 29 December 2026 for the syntax, the start of an application and the renderers. Settle its [open questions](../components.md#8-open-questions) when a step needs them.
- Decide how an instance owns its `state` values and its observers. An observer [can't outlive the places that it reads](../decisions.md#an-observer-reads-places-so-it-cannot-outlive-them), so an instance is not a function that returned.
- A `state` value of a store is changed through the functions of its file. Settle [how a block body of another file calls them](Change%20a%20private%20value%20of%20another%20file%20from%20a%20block%20body.md) first: every event handler with a block body needs it.

## Steps

1. **[`if` and `for` in lists](Build%20the%20items%20of%20a%20list%20with%20if%20and%20for.md)**, apart from components.
   Complete.
2. **Components rendered to a value**: `component`, `property`, elements, `children` and `render`, then `html.render` and `plainText.render`. The renderers are written in Fa, so the interpreter, Bun and native code run the same programs. This step first makes [`std` a package](../components.md#315-the-base-components-are-a-package-in-fa) held by the compiler, with `std.ui`, `std.html` and `std.plainText`.
   Complete on the three engines. The [checker notes](../checker.md#components) describe it and the [conformance programs](../../conformance/level-6/components/) show it.
3. **Updates**: live properties, `mutable property`, `mount`, and the parts of a tree that appear, move and go away. A renderer that prints each operation shows a missing update and a useless one.
   Complete on the three engines, in the [display project](../../conformance/modules/level-6/display/). The [design](../components.md#5-implementation) says how an instance lives on a display.
4. **The DOM**: the `web` target, an entry that exports a component, the `renderer` field and the files of the primitives.
   Complete. The [driver tests](../../packages/driver/tests/page.rs) run pages with a small document, and random pages show in Chromium what their model says.

Left for later: the `ios` target and UIKit, the other native renderers, the takeover of a page already rendered, hot reloading, several windows, and a `for` over a `Pool` (level 7). [A task tied to a component](Tie%20a%20task%20to%20a%20component.md) and [the blocking calls of a page](Refuse%20a%20blocking%20wait%20in%20a%20page.md) have notes of their own. [A row given to a mutable property](Give%20a%20row%20of%20a%20collection%20to%20a%20mutable%20property.md) and [an equal object given again](Keep%20an%20element%20whose%20values%20did%20not%20change.md) have notes of their own.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
