---
status: todo
priority: P1
milestone: alpha
area: Types
depends-on: ["[[Keep possible absence when assigning a generic value]]"]
tags: [types, generics, optionals, checks, flow]
---

# Preserve absence in negative tests on generic parameters

[Test a parameter of type `P` directly](../reviews/repros/alpha-projections/generic-negative-test.fa). At `70d392588` both checker paths issue only `W-CMP-1` saying the test is always true. For `P = Integer?` and `none`, the assignment does not happen. The accepted addition prints `NaN` on Bun and Node and 1 on native O0 and O3. Replacing the parameter with `Integer?` produces the required `E-OPT-1`.

Keep the absent path live for an unconstrained parameter or a bound admitting absence. Check negation, both branch orders, an explicit `else` assigning `none`, and the early-return control where the addition is safe. A bound of `Integer` cannot be absent and the legal call prints 42. Do not grant new operators on bare parameters. Preserve the existing positive test and pattern restrictions, including `E-CMP-7` and `E-WHEN-3`. Reuse the same evidence as [optional assignments](Keep%20possible%20absence%20when%20assigning%20a%20generic%20value.md). This case has no assignment to a generic slot.

After restoring the feasible edges, remove `W-CMP-1` for the open and optionally bounded inverse tests. Retain the true warning for `P: Integer`, and the ordinary refusals for positive tests and patterns on bare parameters. Check a continuation known to have `None` separately from one reached with both values. When the present branch returns and the absent branch writes 41, the addition must pass and print 42.
