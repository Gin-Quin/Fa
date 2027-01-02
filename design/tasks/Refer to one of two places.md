---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, references]
ids: []
depends-on: []
---

# Refer to one of two places

`use` only follows a path. It can't choose between two places, even when both live as long:

```fa
use theme = custom ?? standard -- error: REF004
use target = if isNew { created } else { existing } -- error: REF004
```

A reference can [change its place](../../documentation/values/declaring-values.md#changing-what-a-reference-designates), but only inside one owner: an item of `players` for another one. With two owners, the program copies one of the values, or moves the code that follows to a function and calls it in each branch.

## Acceptance

- Both lines compile. A change of `custom` or of `standard` ends the reference, and a write through a `mutable use` changes the chosen one.
