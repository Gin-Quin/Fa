---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, modules, generics, checks, incremental]
---

# Retain the declaration that supplies nested type names

[Two records with the same fields](../reviews/repros/alpha-callable/children/library/Outer.fa) each declare a different `Bucket`. [The package](../reviews/repros/alpha-callable/children/package.fa) exports `ShelfB`, whose `Bucket` has only `z`. Both analysis paths at `70d392588` and `ed4fae1fc` accept [a construction with x](../reviews/repros/alpha-callable/children/application/main.fa). Replacing both occurrences of `x` with `z` gives `E-OBJ-2`, `E-OBJ-1` and `E-OBJ-5`. Require the opposite. The valid program must print 42.

Use the declaration selected by [nested lookup](../../documentation/types/declaring-types.md#types-inside-a-type) through each alias. Check both declaration orders, a qualified namespace, a `use` alias and an identity alias `Id<ShelfB>`. An optional, array or union does not expose a contained type's children. Keep private siblings hidden.

The declaration must survive discarding the provider tree, forwarding through another file, switching the alias between equal layouts and undoing the edit. Preserve old reports and check reuse of independent readers. [Copy requirements for imported owners](Retain%20generic%20owner%20parameters%20in%20imported%20copy%20checks.md) need the same selection.

In the [local example](../reviews/repros/alpha-ownership/self-nested.fa), spell the result type as `B.Inner`. The standalone checker and both package analysis paths still report `E-TYPE-1` on `a5756760d`. With `Self.Inner`, reversing the declarations or removing `A` lets the package print 2. Require the same output through `Self.Inner`, an alias and a qualified import. Exercise each step of a chain with equal layouts, distinct children, and a type argument used only by the child. Keep an absent child absent.

[Call the child function](../reviews/repros/alpha-ownership/self-inner-call.fa) through `Outer.Inner.get()` and `Self.Inner.get()`. Cover aliases, inline declarations and one more step to `End`. Preserve the exact declaration at each step. With both functions present require 2. Keep the same answer when only the child declares `get`. If only the outer type declares it, require `E-OBJ-5` on the final name. On `387598abe` the explicit path can fall back to the outer function. Priming the child by its own name is insufficient.

[Separate the method argument from an enclosing parameter](../reviews/repros/alpha-ownership/nested-constraint.fa). The layouts differ. `Inner.get` has no owner parameters of its own. Its first binding supplies `Second.describe`. Require `second`. A trial lexical correction at `5037b07c8` passes the outer argument instead on Bun, Node and web, printing `first`. Both native levels still print `second`. Reverse the arguments and require `first`. Verify the selected function, its actual owner, ordered bindings and method implementation in addition to the output.

In `library/Outer.fa`, use `type Shelf = { x: Integer, type #Hidden = Integer, type Visible = Integer }` with one declaration per line. Export it with `export type = Shelf`. A consumer declaring `let a: library.Outer.#Hidden = 2` and `let b: library.Outer.Visible = 40` can print their sum 42 on Bun at `47ba7c5dd`. Both analysis modes accept the private name. Require only the public child to be accessible to the consumer. Preserve use of the private type within its declaring scope. Test direct and forwarded paths, a public alias of a file-local record and sibling names.

Check [private member access](../../documentation/getting-started/syntax-basics.md) at the name used. Require one `E-OBJ-4` at `#Hidden` for a denied child of a record. Permit the declaring type's lexical body, including nested declarations. An enclosing namespace's private entry still gets `MOD009`. Preserve a deliberate public alias of a private child. Check same-file uses outside the body and qualified uses through aliases. Resolve later steps only after access to the named child succeeds.

For `Box<Item>` with field `x: Integer` and nested declaration `type Value = Item`, assign a string to `Box<Box<String>>.Value.Value`. On `13a1a2b7c` the local case gets `TY007` on the second `Value`. Exporting the intermediate child and looking up the remaining step from another file gives `TY008`. Even `Box<String>.Value` still expects `Item`. Require the actual projected argument at each step. Check one, two and three levels, local and forwarded aliases, `Integer` and `String`, and `E-TYPE-1` on the wrong value for each.

Also declare `Inner` in `Box<Item>` with its own `type Value = Item` and `function echo = (input: Item): Item => input`. Set `type Alias = Box<Integer>.Inner`. Both `let value: Alias.Value = 42` and `let answer: Integer = Alias.echo(42)` must work. At the same revision the type still expects `Item` and the call cannot find `echo`. Retain the enclosing argument for this child even after an import or a second forwarding file.

Verify the captured call in native builds as well as both JavaScript engines. A trial resolving the names on top of `aab22bd8b` checks the call but leaves `Item` unbound when declaring the return type of `echo`. Require 42 from the integer call and the original string from a second call through `Box<String>.Inner` in the same program. Check the local declaration and the split package at both optimization levels. Preserve the order of the method's own arguments when the child declares no parameters.

Omit both aliases, leave the generic declaration in place and print 42 without calling `echo`. At `13a1a2b7c` even this program fails to build natively at the declaration of `echo`. A function returning `Item?` with body `none` also fails. Repeat locally, in a module exporting an unrelated function and in one exporting `Box<Integer>` and an unrelated function. Both native levels build and print 42 when `echo` uses only `Integer`, belongs directly to `Box` or is absent. Require the same output in all cases. A nested function can depend on a generic enclosing type even when its immediate owner has no parameters.
