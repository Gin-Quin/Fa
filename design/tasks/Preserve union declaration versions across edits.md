---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, generics, unions, incremental, tests]
depends-on: ["[[Complete pending union payloads before publishing types]]"]
---

# Preserve union declaration versions across edits

Change [a literal payload](../reviews/repros/ownership-categories/retained-instance-before.fa) to [an array](../reviews/repros/ownership-categories/retained-instance-after.fa) and add the assignment from [the diagnostic probe](../reviews/repros/ownership-categories/store_reader_review.rs). On `a2895d6a0`, a reused session misses `E-TYPE-1` from a fresh session. Starting from the array declaration and making the opposite edit leaves a spurious `E-TYPE-1`. The single-file session shows three failing edits in each direction, with two returns to the original declaration. In a package, both sequential updates and the incremental pipeline reproduce the discrepancy on three complete edit and undo cycles, with one and three analysis threads.

Keep the logical declaration and argument identities stable. The old and new analyses must simultaneously answer with their own payloads, even for an argument used in both versions. Preserve [all retained readers](../reviews/repros/ownership-categories/README.md), including downstream engines. Reuse an equivalent definition across unchanged analyses. Invalidate affected readers of nested types, concrete exports and forwarded interfaces on a real change. Compare both pipelines, retained and rehydrated reports, different publication orders, cycles and shared definitions. Check that comment-only edits and unrelated units still reuse their results. Measure both full and single-edit cost.
