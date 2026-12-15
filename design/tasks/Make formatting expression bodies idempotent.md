---
status: todo
priority: P1
milestone: alpha
area: Formatting
tags:
  - tooling
  - tests
  - formatting
---

# Make formatting expression bodies idempotent

**`fa format` is not idempotent on an expression body that is an `if` / `else if` chain too long for one line.**
`function choose = (number: Integer): Choice? => if number > 10 { none } else if number > 5 { Choice.Empty } else if number > 0 { … } else { … }` on one line of 134 columns: the first pass breaks after `=>` and inside the last blocks only, the second pass puts the chain back on the signature's line and opens every block that doesn't fit; the second form is stable. `formats_the_files_of_the_repository` (`cargo test -p fa-formatter --test corpus`) failed on `main` for `packages/cli/tests/programs/optional-union-when-arms.fa`, now written in the stable form. Program: `fa-lead/reports/repros/cleanup-2026-12-10/format-not-idempotent.fa` (`fa format` twice).

## Alpha validation

The unchanged [record projection comparison](../reviews/repros/alpha-projections/selected-equality.fa) from 00694554a now blocks the formatter corpus on the alpha integration branch. Run `cargo test -p fa-formatter --test corpus` on a14ae3d95 or pipe the example through `fa format -` twice, saving each output. The first pass moves the call below the arrow. The second moves it back next to the arrow because the nested argument has wrapped. A third pass leaves that layout intact. The original conditional and this call both require a stable layout on the first pass. Preserve the source examples, comments, expression structure, indentation and line width rules. Check short and already multiline bodies as well as a body crossing the width limit. Keep the corpus check enabled.
