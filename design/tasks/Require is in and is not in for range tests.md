---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, ranges, patterns, checker, formatter, tests]
ids: []
---

# Require is in and is not in for range tests

Use the same operator when an interval is written in place and when it is stored in a variable. Today the [checker](../../packages/checker/src/membership.rs) warns on `score is in 0..60` and the [formatter](../../packages/formatter/src/printer.rs) removes `in`. Reverse that rule for range tests. This revises the [earlier membership decision](Decide%20the%20scope%20of%20is%20in.md).

```fa
let passing = 60..=100
let passed = score is in passing
let failed = score is not in 60..=100
let validIndex = index is in 0..items.length
```

## Language rule

- Require `is in` or `is not in` for both inline and stored ranges. Keep `..` exclusive and `..=` inclusive at the upper end. Allow missing bounds and parentheses. Bare `in` does not become a Boolean operator.
- If a group of alternatives contains a range, apply the operator once to the whole group. For example, migrate [the JSON reader](../../packages/std/library/json/Reader.fa) to `self.next() is not in (45 | 48..=57)`. Also accept unparenthesized alternatives such as `traced(5) is in 1 | 3..6`. Keep the order and short-circuiting of the alternatives. For `is not in`, negate the whole match. Evaluate the subject once in either form.
- Keep `x is Integer`, `x is not none` and `x is 1 | 2`. In a `when` branch, keep `1..=3 => "Q1"` and mixed alternatives as patterns. Leave collection membership, iteration, references and slicing alone.

## Acceptance

- Retire `W-RNG-1` and the advice to remove `in`. Reject `x is 1..=12` and `x is not 1..=12` with a diagnostic pointing to the missing `in` and showing the corrected test. Keep useful diagnostics for invalid operands and tests decided by the subject's type.
- Make the default formatter migrate both old spellings, including parenthesized tests and mixed alternatives. A range nested inside a slice or a call does not turn the surrounding test into a range test. Preserve comments, precedence and grouping. Verify a second pass changes nothing and disabling rewrites preserves the source operators. Update the [formatter tests](../../packages/formatter/tests/format.rs).
- Preserve [pattern analysis](../../packages/checker/src/when.rs) for inline ranges, including optional and union subjects, saved Boolean tests, exclusions after an early return and narrowing on both outcomes. Keep the existing proof rules for literal ranges in predicates, `where` and `ensures`. A stored range still reads its current bounds.
- Evaluate the subject once, before the bounds. Evaluate each reached bound at most once. Test side effects, skipped alternatives and a stored range whose evaluation changes the subject. Cover empty, open, negative, inclusive and exclusive ranges, including the last representable integer.
- Update [ranges](../../documentation/values/ranges.md#matching-a-range), [logical operations](../../documentation/operations/logical.md), conditionals, contracts, the reference and [checker design](../checker.md). Migrate the standard library, examples, active fixtures and generated expectations. Keep deliberate rejection and migration cases.
- Exercise the parser, checker and formatter. Run [membership](../../conformance/level-1/ranges/membership.fa), [single evaluation](../../conformance/level-1/is/the-subject-is-evaluated-once.fa), integer union and contract cases on the interpreter, JavaScript and native engines. Check the website snippets.

This change stands on its own. The syntax of integer types is a [separate task](Replace%20integer%20min%20and%20max%20with%20where%20self%20refinements.md).

## Result

`296b280af`

- [One function of the syntax tree](../../packages/parser/src/typed_syntax_tree.rs) says whether a pattern has a range. The checker and the formatter both use it.
- `E-CMP-5` replaces `W-RNG-1` and [shows the corrected test](../../packages/checker/tests/cases/ranges/without-in.fa). The test is then checked as if `in` was there, so one missing word gives one error.
- `in` before [alternatives without a range](../../packages/checker/tests/cases/ranges/without-in.fa) is `E-CMP-6`. The message says to remove it.
- The programs of `conformance/level-1/ranges/` compare a range [in place and stored](../../conformance/level-1/ranges/in-place-or-stored.fa) up to the last integer, and print [the order of evaluation](../../conformance/level-1/ranges/evaluation.fa). A [compile-time condition](../../conformance/level-7/compile-time/ranges.fa) narrows its constant too.
