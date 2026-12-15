---
status: todo
priority: P1
milestone: alpha
area: Formatting
tags: [tooling, formatting, tests]
---

# Keep call arguments split around wrapped arguments

Format `outer(f(Item { text = "…", o = yes }), [2])` on one line, replacing the ellipsis with 81 lowercase ASCII a characters. At `c823d22e8` the first invocation of `fa format -` splits the outer call after the opening parenthesis. The second pulls the first argument up and changes the inner layout. Keep the standard split on the first pass. Check a wrapped record directly in the first position and a second record in the final position too.

Keep the existing compact forms when the first argument is a block lambda or a nested call can stay against the parenthesis. Check a lambda calling `show(message, [1])` before a second argument `[2]` with an 81-character string in place of `message`. Both a short list and an initially vertical list must keep their first formatted layout.

Check the [single-pass rule](../decisions.md#formatting-must-reach-a-fixed-point-in-one-pass) with and without rewrites. Preserve syntax, comments and required separators. Repeat at nearby widths and inside an [expression body](Make%20formatting%20expression%20bodies%20idempotent.md). The extra level of indentation there makes this a prerequisite for the alpha corpus correction.
