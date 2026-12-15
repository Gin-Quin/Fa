---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, references, tasks, checks, generics]
---

# Reject moves from borrowed results of started calls

[Start a call lending a task from an array](../reviews/repros/alpha-collection/start-borrowed-task.fa) or [immediately await an optional resource from a generic call](../reviews/repros/alpha-collection/start-borrowed-generic.foreign.fa). Both package checks at `8cf0cddbc` accept all 24 starts across task and resource elements, optional and required elements, declarations, stored functions and generic declarations, named and immediate waits. All twelve ordinary `let` bindings get `MEM002`. All twelve ordinary `use` bindings are valid.

A [task result](../../documentation/advanced/concurrency.md#tasks) must be able to own its value. Apply the same restriction on taking a borrowed element at creation, including through a generic instantiation and before cancellation. Preserve detachable-call diagnostics, fresh owned values, shared handles, copyable elements and ordinary loans. Check edits, imports and both analysis paths. Compare [collection loans](Preserve%20loans%20from%20collection%20calls%20in%20the%20analyzer.md) and [union projections](Record%20generic%20copy%20requirements%20through%20union%20projections.md).
