---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, tasks, closures, references, workers]
---

# Keep disjoint field borrows in started blocks

[Capture one pool field and replace its sibling](../reviews/repros/alpha-workers/ownership/block-second-write.fa). The standalone checker on `5fff5e1ba` rejects this with `REF013`. With `start submit(held.first)` instead of `start do { await submit(held.first) }`, the checker accepts the same independent change. Replacing the first field is correctly rejected in both forms.

A captured read proven to name one field borrows that field. Keep a whole-owner borrow where the task can access the whole value or the path is unknown. Check the same field versus a sibling through aliases and method receivers. Preserve legal shutdown of a sibling while [checking overlapping shutdown](Prevent%20pool%20shutdown%20while%20a%20submitter%20still%20needs%20it.md).

The reproduction currently pins the false refusal. Remove its refusal marker when the field-sensitive check accepts this case. Retain the same-field negative test.
