---
status: backlog
priority: Non classée
milestone: beta
area: Generics
tags: [generics, types, modules, checks]
depends-on: ["[[Retain generic owner parameters in imported copy checks]]"]
---

# Resolve generic applications of types nested in records

Declare `type Dummy<T> = { x: T }` [inside a record](../../documentation/types/declaring-types.md#types-inside-a-type) called `Outer`. Construct `Outer.Dummy<Integer> { x = 42 }` locally or from another file. Repeat through `library.Outer.Dummy<Integer>`. On `70d392588` both package paths give `AN001` in all three cases. The equivalent namespace application and a nongeneric nested type work.

Resolve the exact owner and declaration before applying the ordinary generic checks. Preserve the [imported copy requirement](Retain%20generic%20owner%20parameters%20in%20imported%20copy%20checks.md) when a method copies an array of the nested type's parameter. A task argument must give `MEM003` even if that parameter does not occur in a field. Check the corresponding move and same-name siblings, bounds, privacy and invalid argument counts.
