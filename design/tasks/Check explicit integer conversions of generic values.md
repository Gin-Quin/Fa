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

Hold general acceptance until [JavaScript arithmetic](Use%20the%20selected%20integer%20type%20for%20JavaScript%20arithmetic.md) and [compile-time arithmetic](Evaluate%20generic%20integer%20arithmetic%20at%20compile%20time.md) handle computed inputs. An expression can have the same generic type as a stored value. Convert the result of the operation, evaluating it once. Keep the arithmetic check separate from the conversion check.

In the example above, try `Int8(x + x)` with `Integer` inputs 100 and 21. Require the handler to catch the conversion of 200 and print −1, then print 42. For `Int8(x + 1)` with `Int64` inputs 21 and 127 require 22 and −1. At the same revision both generic cases still get `E-NUM-16`. Both concrete equivalents give the expected output across JavaScript and native builds with overflow checks on and off. Also constrain `T` to `Integer<min = 200, max = 300>` and convert `x` directly. Require static `E-NUM-10` even with a handler, as for the concrete range.
