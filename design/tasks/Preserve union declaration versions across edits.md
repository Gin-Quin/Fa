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

Change only `library/Input.fa` in a two-module package. Start with `export type = Union { Part = { slot: { x: Integer } }, Other = { slot: { x: Integer } } }`. Define `A` as a record with just `x: Integer` in the consumer. Pass the whole imported union in a loop to a parameter of type `{ slot: A | B }?`, with `B` containing only `y: Integer`. Change `Part.slot` to `{ z: Integer }`, undo and repeat. On `a14ae3d95` both fresh checks give `E-TYPE-1` on the changed input. A reused session and the package pipeline with a prior analysis miss that diagnostic. Check the reverse order too.

After [record choice validation](Reject%20ambiguous%20union%20choices%20inside%20record%20fields.md), changing the payload to `{ x: Integer, y: Integer }` must instead produce `TY041`. Require the same diagnostic and location as a fresh check for every edit, undo and replay with one or several threads. Keep an ordinary structural record provider as a control.
