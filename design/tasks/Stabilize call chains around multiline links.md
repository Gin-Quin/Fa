---
status: done
priority: P1
milestone: alpha
area: Formatting
tags: [tooling, formatting, tests]
---

# Stabilize call chains around multiline links

Format this input with `fa format -`. Replace `CHOICE` with `if one { first } else if two { second } else if three { third } else if four { fourth } else { last }` on the same line.

```text
let values = data.map(first
.map(CHOICE)
.filter(check)).filter(check).count()
```

At `c823d22e8` only the second pass breaks the outer chain before the dots. Choose that layout on the first pass once the inner expression requires the split. Compare the same outer chain with an initially multiline argument. Keep ordinary single accesses and short calls unchanged. Check the available width after every split link.

Check the [single-pass rule](../decisions.md#formatting-must-reach-a-fixed-point-in-one-pass) with and without rewrites. Preserve syntax, comments and required separators. Repeat at nearby widths and inside an [expression body](Make%20formatting%20expression%20bodies%20idempotent.md). The extra level of indentation there makes this a prerequisite for the alpha corpus correction.
