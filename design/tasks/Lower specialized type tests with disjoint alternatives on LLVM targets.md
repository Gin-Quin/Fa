---
status: todo
priority: P2
milestone: alpha
area: Native
tags: [native, codegen, generics, optionals, patterns]
---

# Lower specialized type tests with disjoint alternatives on LLVM targets

[Apply one predicate to integer and string optionals](../reviews/repros/alpha-projections/generic-type-pattern.fa). The value can match either `none` or `Integer` across the applications. For a string optional only absence can match. Require 7, 7 and 42 in order. At `70d392588` both checker paths accept the program and Bun and Node print the expected lines. Native O0 and O3 reject the type pattern at line 2.

Reverse the two alternatives and the order of application, and use Booleans instead of strings. Keep the matching member and all checks that can succeed in each specialization. Check non-generic controls and a present value as well as absence. [Checking each alternative in the source](Check%20each%20alternative%20of%20a%20type%20test.md) is a separate issue. The generic body here needs both alternatives.
