---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, workers, native, ownership]
---

# Prevent pool shutdown while a submitter still needs it

[Start a submitter and shut down its pool before its first turn](../reviews/repros/alpha-workers/submit/shutdown.fa). Native builds at both optimization levels wait indefinitely on `5fff5e1ba` and `fca905162`. Moving `pool.shutdown()` after `await waiting` prints `42`. Direct use after shutdown already reports `MEM002`.

The same problem occurs after a room grant on both revisions. In [the full queue fixture](../../packages/codegen-llvm/tests/programs/async-worker-submit-room.fa), leave the second submitter alive after cancelling the queued job. Send to the held worker with a blocking call, shut down the pool before yielding, then await the submitter. Its job can be queued after all workers have stopped.

Account for outstanding borrowers when stopping a pool. A pending call must never be left waiting on a pool with no workers. Preserve shutdown after the borrower finishes or is cancelled and check queued jobs separately. This can happen with a literal work argument and an unbounded queue, independently of [submission order](Evaluate%20worker%20pool%20submissions%20before%20reserving%20room.md).
