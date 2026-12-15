---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, checks, tasks, concurrency, workers]
depends-on: ["[[Reject copies of unique handles and their owners]]"]
---

# Check moves of unique handles against pending task borrows

[Move a pool](../reviews/repros/alpha-workers/ownership/move.fa) while a started submitter still needs it, then shut it down through the new name. The standalone checker accepts this on `5fff5e1ba`. Bun and Node stop with code 101 and native waits indefinitely. A [moved worker](../reviews/repros/alpha-workers/ownership/worker-move.fa) can print 42 but the [move is forbidden](../../documentation/advanced/concurrency.md#using-workers). Replacement in the same position already gives `REF013`.

Report `REF013` at the overlapping transfer itself, including declarations, assignments, field moves, enclosing records, conditional stores and detached arguments. Do not defer the error until shutdown. Preserve `MEM002` for reuse of a moved owner or an attempt to move through a borrowed owner, and `REF001` for stale aliases. After all borrowers end, a real move must still succeed. Keep independent fields usable.
