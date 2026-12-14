---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - strings
  - tests
  - reactivity
---

# Resolve module value uses by identity

**`other_code_names` compares names by text (lender-module-values, architect's follow-up 2).**
A module-level value is not the top level's own when a function of the file has a parameter or a local of the same name: `mutable scores` lent by the top level beside a parameter `scores` is a false `REF013` (renamed in `task-borrows-escape.fa`), the back-edge rule forgets its facts, and a loop of the top level over it that waits is `REF012` (`list` beside `fill`'s parameter `list`: `design/reviews/repros/task-borrows-kept/review-1/f1-top-level-parameters.fa`, line 27). In a test file with a `start` or a `watch`, every test that lends a module-level value it names is refused (`design/reviews/repros/lender-module-values/review-1/in-test/start.test.fa`). By symbol instead.

[Reactive calls and aliasing](../todo.md#Reactive%20calls%20and%20aliasing)
