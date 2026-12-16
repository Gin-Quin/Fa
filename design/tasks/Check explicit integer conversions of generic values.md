---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, generics, numbers, checks, javascript, tests]
depends-on: ["[[Convert generic integer results to their JavaScript representation]]"]
---

# Check explicit integer conversions of generic values

```fa
function echo = <T: Integer>(x: T): Int8 throws ArithmeticError => try Int8(x)
```

On `13a1a2b7c` the standalone and package checkers give `E-NUM-16` along with diagnostics for an unnecessary `try` and `throws`. With a concrete `Integer` input the same [conversion](../../documentation/types/type-conversion.md#numbers) works. Call with 41, 300, −129, −128, 127 and 128, handling failure with `catch _ => -1`. Require 41, −1, −1, −128, 127 and −1 for both `Integer` and `Int64` arguments, explicit or inferred. Preserve the failure even with overflow checks off.

With an `Int8` or `Integer<min = -10, max = 10>` constraint, omit `throws` and `try`. The conversion cannot fail. Both package checkers still give `E-NUM-16`. Require 9 and −9 from those inputs. Keep invalid conversions from unrelated types rejected, and require error handling whenever an input outside the destination range is possible.
