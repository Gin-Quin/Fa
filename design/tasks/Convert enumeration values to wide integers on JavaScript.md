---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - types
---

# Convert enumeration values to wide integers on JavaScript

JavaScript leaves the numeric representation unchanged for a wide destination: with `type Big = Enum { small = 1, large = 100000 }` and `let other: Int64 = 9007199254740993`, `Int64(Big.large) + other` stops Bun with `TypeError: Invalid mix of BigInt and other type in addition` and prints `9007199254840993` natively (checked on `3e6340a2`, 2026-12-09; the analyzer's range check exists: `Int8(Big.large)` is `E-NUM-16`).

[3. Completeness](../todo.md#3.%20Completeness)
