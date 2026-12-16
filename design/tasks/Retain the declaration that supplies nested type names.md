---
status: todo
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
