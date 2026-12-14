---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - calls
  - reactivity
---

# Track reactive sources after variadic spreads

**A spread beside other values given to a variadic parameter gives no source to the values from the spread on.** `f(first, ...rest, second)`: the table holds their places, the engines don't know their index (natively `variadic_array` knows the offsets; JavaScript needs the spreads' lengths); no program yet (`f(first, ...rest, second)` with a generic variadic, `STR005` otherwise).

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
