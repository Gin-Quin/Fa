---
status: blocked
priority: P1
milestone: alpha
area: Formatting
depends-on: ["[[Keep call arguments split around wrapped arguments]]", "[[Keep operation breaks around multiline operands]]", "[[Stabilize call chains around multiline links]]"]
tags:
  - tooling
  - tests
  - formatting
---

# Make formatting expression bodies idempotent

**`fa format` is not idempotent on an expression body that is an `if` / `else if` chain too long for one line.**
`function choose = (number: Integer): Choice? => if number > 10 { none } else if number > 5 { Choice.Empty } else if number > 0 { … } else { … }` is abbreviated here. On the original 218-column line the first pass breaks after `=>` and inside the last blocks only, the second pass puts the chain back on the signature's line and opens every block that doesn't fit; the second form is stable. `formats_the_files_of_the_repository` (`cargo test -p fa-formatter --test corpus`) failed on `main` for `packages/cli/tests/programs/optional-union-when-arms.fa`, now written in the stable form. Program: `fa-lead/reports/repros/cleanup-2026-12-10/format-not-idempotent.fa` (`fa format` twice).

## Alpha validation

The unchanged [record projection comparison](../reviews/repros/alpha-projections/selected-equality.fa) from 00694554a now blocks the formatter corpus on the alpha integration branch. Run `cargo test -p fa-formatter --test corpus` on a14ae3d95 or pipe the example through `fa format -` twice, saving each output. The first pass moves the call below the arrow. The second moves it back next to the arrow because the nested argument has wrapped. A third pass leaves that layout intact. The original conditional and this call both require a stable layout on the first pass. Preserve the source examples, comments, expression structure, indentation and line width rules. Check short and already multiline bodies as well as a body crossing the width limit. Keep the corpus check enabled.

Compose this rule with the enclosing layout. At `c823d22e8` a call whose first argument is a lambda can keep the arguments on separate lines. Keeping the arrow break alone can make the second pass pull the lambda back next to the opening parenthesis. Use a first argument of the form `() => show(message, [1])` with an 81-character string literal in place of `message`, an initial line break inside the list and `[2]` as the second argument. Also nest a conditional in a string concatenation inside the body. The first output must stay stable without introducing avoidable overflow or changing comment attachment.

At an indentation of eight columns, an inner lambda returning an already multiline conditional can need a break after its arrow. With an 82-character condition name, attaching the conditional produces a 101-column line even though the alternative layout fits in 99. Measure the first line at the actual indentation and let later lines break independently. Keep short expressions inline when they fit. Check the surrounding [call](Keep%20call%20arguments%20split%20around%20wrapped%20arguments.md), [operation](Keep%20operation%20breaks%20around%20multiline%20operands.md), [chain](Stabilize%20call%20chains%20around%20multiline%20links.md) and their combined effect before integrating.
