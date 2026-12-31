---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, types, integers, ranges, contracts, generics, blood]
ids: []
depends-on: ["[[Require is in and is not in for range tests]]"]
---

# Replace integer min and max with where self refinements

Use a condition on `self` to restrict the values of an integer type. The same condition should work in a declaration, a guard and a proof. [Blood's Month example](https://blood-lang.org/#refinements) illustrates the idea. Fa can reuse its [range tests](Require%20is%20in%20and%20is%20not%20in%20for%20range%20tests.md) and [contract conditions](../../documentation/functions/contracts.md).

```fa
type Month = Integer where self is in 1..=12
type Hour = Integer where self is in 0..24
type NonZero = Integer where self != 0

function asMonth = (input: Integer): Month? =>
	if input is Month { input } else { none }
```

## Migration

| Current type | Replacement |
| --- | --- |
| `Integer<min = 1, max = 12>` | `Integer where self is in 1..=12` |
| `Integer<min = 0>` | `Integer where self >= 0` |
| `Integer<max = 100>` | `Integer where self <= 100` |
| `Int8<min = -5, max = 5>` | `Int8 where self is in -5..=5` |
| `Integer<min = 0, max = rows - 1>` | `Integer where self is in 0..rows` |

Both old bounds are inclusive. Preserve them even at the target's limits. Use the existing comparison and membership expressions. Do not introduce `Integer<1..=12>` or keep a second spelling for integer bounds.

## Acceptance

- Support named and inline refinements wherever a ranged integer is accepted, including fields, parameters, results, optionals, collections and generic arguments. Bind `self` to the candidate value only inside the refinement. In a method the surrounding receiver remains available outside it.
- Keep function preconditions unambiguous. In `function f = (n: Integer): Integer where n >= 0 => n`, the clause still constrains the caller. Parenthesize an inline refined result, as in `function first = (): (Integer where self >= 0) => 0`. Test nested function types, comparisons inside generics and formatting round trips.
- Reuse the checker's integer facts for ranges, comparisons, chains and exclusions. Require bounds to be constant expressions after substituting generic value parameters. Reject a bound read at runtime even from an immutable `let`. Reject effects and unsupported conditions. Preserve the [empty domain](../../documentation/types/generics.md) as `Never` when `rows` is zero.
- Admit a value when the compiler proves the condition. Check literals, assignments, arguments and returns. Reject an unproved implicit assignment with a diagnostic naming the failed condition. Keep explicit conversions and their existing error behavior. Preserve base storage, target limits, arithmetic inference and compatibility by range.
- Extend `is Month` and `is not Month` to an ordinary `Integer`. Test the condition once when needed, narrow both paths and invalidate stale facts after a write. Use no implicit runtime check on assignment or separate `.check()` API. Verify that four quarter patterns covering `1..=12` exhaust `Month`.
- Accept 1 and 12 as `Month`, reject 0 and 13 on assignment and return `none` for both in `asMonth`. Test an unknown input before and after a guard, a nonzero divisor and [generic matrix indices](../../documentation/types/generics.md). Compare behavior on the interpreter, JavaScript and native engines. Confirm proven assignments add no check in the IR.
- Retire the built-in integer `min` and `max` arguments with actionable migration diagnostics. Leave user-defined generic parameters with those names alone. Migrate type displays, standard library declarations, documentation, examples, active fixtures and snapshots. Check the formatter, conformance suite and website snippets.

The initial scope is [ranged integers](../../documentation/values/numbers.md#minimum-and-maximum-values). Refinements over mutable collections would also need rules for preserving their conditions across mutations.
