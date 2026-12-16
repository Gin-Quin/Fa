---
status: done
priority: P1
milestone: alpha
area: Formatting
tags: [tooling, formatting, tests]
---

# Keep operation breaks around multiline operands

Set `let x = true`. On the next line write `let total = "a" + if x { "…" } else { "c" }` with 77 lowercase ASCII b characters in place of the ellipsis. At `c823d22e8` the first invocation of `fa format -` breaks before the plus sign and in the conditional. The second joins the plus sign back to the first line. Keep the operator break. The same change occurs in `let total = 1 + value(Item { … })` with six comma-separated fields named a through f, each assigned 123456789.

Keep a fitting inline expression such as `a + do {` together. When the first operand spans several lines, measure what follows at the column where the operand ends. Exercise a multiline middle operand, a final call, comments and indentation that crosses the width limit.

Check the [single-pass rule](../decisions.md#formatting-must-reach-a-fixed-point-in-one-pass) with and without rewrites. Preserve syntax, comments and required separators. Repeat at nearby widths and inside an [expression body](Make%20formatting%20expression%20bodies%20idempotent.md). The extra level of indentation there makes this a prerequisite for the alpha corpus correction.
