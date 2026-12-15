---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, tasks, concurrency, references]
---

# Check loans leaving started blocks

[Return a task that reads an array local to a started block](../reviews/repros/alpha-workers/started/loan-inner-name.fa). The standalone checker on `5fff5e1ba` accepts this program, including a direct tail expression `start read(xs)`. An explicit `return child` gets `CONC018`. No value can outlive [the place it borrows](../../documentation/advanced/concurrency.md#tasks-and-references), regardless of the spelling of the exit.

Apply the same escape proof to all exits. Cover local owners, providers and a borrow from outside the block. When the array is declared before the outer start and the returned task carries the loan, the array stays live. Preserve `REF013` for `xs.push(1)` between the two awaits and allow the same write after both. Include an explicit return when the outer loan is proven. Preserve the refusal for an ordinary function returning a task over one of its locals.
