---
status: backlog
priority: Non classée
milestone: alpha
area: Generics
tags:
  - calls
  - types
  - generics
ids:
- WP10
---

# Preserve written callback argument types across instantiation

**The written type of a callback's argument on every instantiation route (lead's decision on the review of T1, 2026-11-25).**
A method a constraint requires is never chosen among the types that have the same fields (`missing_method`, `check/generics.rs`): where the written type of the argument isn't known, the program is refused with `GN018` (annotate the callback's parameter, or write a lambda). Known today: the parameters bound by the generic call the callback is given to (`each(cats, describe)`), the receiver of a method (`cats.map(describe)`, through fields `self.items.map`), the data of a generic union member. Refused today, though the type is determinable: a callback instantiated by an annotated result (`let names: Array<String> = cats.map(describe)` where the expected type binds first: `fixes/expected-map.fa`), a callback given to a monomorphic function whose parameter is a written object type (`fixes/monomorphic-call.fa`), a callback passed through a nested callback parameter (`fixes/nested-callback.fa`), an annotated callback over a generic owner (`Pet<String>`, `fixes/generic-owner-expected.fa`), a function value sunk into an annotated function type (`let f: (cat: Cat) => String = describe`: the written types of a function type's parameters are not carried), and any argument whose expression has no written type (an anonymous object literal, a call whose result type is inferred). Cases `types/3.11-generics/gn-callback-written-type-unknown-*.fa` (repros under `fa-lead/reports/repros/generic-constraints-everywhere/`). Separately, ordinary method calls (`value.describe()`) still fall back to the first declaration with the same fields in `type_function` (`check/type_decls.rs`) when the receiver's written type is unknown: the same rule should apply there.

An imported function type can determine the result of a callback. Give two records with the same fields distinct `sound` methods. Use `Make = () => Cat` and `Maker<T> = () => T` with `Maker<Dog>`. Both `describe(make())` calls get `GN018` on `1a904fba1`, although a direct factory succeeds. Preserve the written parameter and result types through aliases, nested fields and substitutions. Check the exact selected methods after the provider's syntax tree is released. Retain the diagnostic when the type is genuinely unknown.
