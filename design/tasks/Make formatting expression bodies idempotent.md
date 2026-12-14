---
status: backlog
priority: Non classée
area: Formatting
tags:
  - tooling
  - tests
  - formatting
---

# Make formatting expression bodies idempotent

**`fa format` is not idempotent on an expression body that is an `if` / `else if` chain too long for one line.**
`function choose = (number: Integer): Choice? => if number > 10 { none } else if number > 5 { Choice.Empty } else if number > 0 { … } else { … }` on one line of 134 columns: the first pass breaks after `=>` and inside the last blocks only, the second pass puts the chain back on the signature's line and opens every block that doesn't fit; the second form is stable. `formats_the_files_of_the_repository` (`cargo test -p fa-formatter --test corpus`) failed on `main` for `packages/cli/tests/programs/optional-union-when-arms.fa`, now written in the stable form. Program: `fa-lead/reports/repros/cleanup-2026-12-10/format-not-idempotent.fa` (`fa format` twice).

[3. Completeness](../todo.md#3.%20Completeness)
