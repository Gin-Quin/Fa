---
status: backlog
priority: Non classée
area: Unions
tags:
  - types
  - checks
  - unions
---

# Check each alternative of a type test

**The alternatives of `is` are not checked one by one.**
`value is "north" | "east"` on a `"north" | "south" | Integer` is accepted though `"east"` can't match (`design/reviews/repros/architect-four-questions/w4.fa`), where `when` reports `E-WHEN-3` for the arm `"east"`, and `is "east"` alone is `E-WHEN-3` since is-literal-pattern: `pattern_test` (`check/ops.rs`) tests a literal's overlap (`pattern_overlap`) only for the whole pattern of an `is` (`verdict` set), not for the alternatives it calls itself with no verdict (as for `when` arms and `is in` items, which must not report it twice or newly).

[Unions and patterns](../todo.md#Unions%20and%20patterns)
