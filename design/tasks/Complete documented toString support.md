---
status: backlog
priority: Non classée
area: Runtime
tags:
  - strings
  - runtime
---

# Complete documented toString support

**`toString()` is missing where `strings.md` promises it.** Interpolation accepts every data value, but `.toString()` is refused on an object and a `Range` (`E-OBJ-5`), an array and a tuple (`AN001`), and a value of a type parameter (`GN016`): `let point = Point { x = 1 }` then `point.toString()`, `[1, 2].toString()`, `(1..3).toString()`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
