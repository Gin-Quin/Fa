---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, records, comptime]
---

# Escape JavaScript fields consistently in compile-time records

For [an object built at compile time](../reviews/repros/alpha-transport/constant.fa), Bun at `1a904fba1` reads `undefined` for `constructor`, `__proto__` and `toString`, both directly and after copying. Native reads `1 2 3` twice, and both engines print `4 5 6` for the runtime control.

Use the same field names for emitted constants, ordinary records, copies and accesses. Include nested data, discriminant tests and a regular field as a control.
