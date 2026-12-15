---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Check moves of unique handles against pending task borrows]]", "[[Keep the receiver borrowed by a started call]]", "[[Keep disjoint field borrows in started blocks]]"]
tags: [tasks, concurrency, workers, native, ownership]
---

# Prevent pool shutdown while a submitter still needs it

[Start a submitter and shut down its pool before its first turn](../reviews/repros/alpha-workers/submit/shutdown.fa). Both analysis pipelines accept this. Bun and Node stop with a deadlock (101). Native builds at both optimization levels wait indefinitely on `5fff5e1ba` and `fca905162`. Direct use after shutdown already reports `MEM002`.

The [unique handle rules](../../documentation/advanced/concurrency.md#using-workers) make a pool parameter a borrow. Both pipelines also accept moving the pool to another name and shutting it down there, borrowing and shutting down the same record field, starting the call inside `start do`, or returning `start submit(pool)` from a helper and shutting down before awaiting the returned task. Each variant gives the same deadlock on Bun and Node and hangs on native at both levels.

The same problem occurs after a room grant on both revisions. In [the full queue fixture](../../packages/codegen-llvm/tests/programs/async-worker-submit-room.fa), leave the second submitter alive after cancelling the queued job. Send to the held worker with a blocking call, shut down the pool before yielding, then await the submitter. Its job can be queued after all workers have stopped.

Report `REF013` at a shutdown that overlaps a pending borrower. Identify the borrower and suggest awaiting or cancelling it first. Keep `CONC019` for stopping an individual worker with a pending call. A pending call must never be left waiting on a pool with no workers. This can happen with a literal work argument and an unbounded queue, independently of [submission order](Evaluate%20worker%20pool%20submissions%20before%20reserving%20room.md).

Keep the passing cases on all four builds. Shutting down another pool or a sibling field prints `42`, as does awaiting the submitter first. Cancelling it first exits silently. Once `await pool.submit(…)` has admitted a job, shutting down before awaiting that job still prints `42`. In the full queue case, awaiting the submitter before shutdown prints `1` then `42` on all four builds. Premature shutdown prints `1` before the deadlock on Bun and Node and hangs on native.
