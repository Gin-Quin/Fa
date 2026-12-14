---
status: backlog
priority: Non classée
area: Closures
tags:
  - native
  - generics
  - types
  - closures
---

# Split native builds with generic function coercions

**Natively, a package using a generic function value given where a generic function type of another class is expected is compiled as one module.**
`attemptBoth(never)` with `never = <U>(other: U): String` and `callback: <U>(other: U) => String throws Failure` (`packages/cli/tests/programs/generic-value-wider-errors.fa` as a package): `class_adapter_table` (`lower/generic_values.rs`) reports it unsupported when compiled per unit, so the build falls back to one module (`fa build --verbose` says so; the program runs right); per unit, the adapter's table would be recorded for the driver like the others (`record_generic_table`) and its entries defined in the producer's wave.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
