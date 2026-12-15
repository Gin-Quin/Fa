---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Keep native channel storage alive through wait withdrawal]]"]
tags: [tasks, native, concurrency, workers, ownership]
---

# Retire a timed out native pool slot before replacing it

A [timed out pool job](../../documentation/advanced/concurrency.md#3-worker-pools) can still be running when the caller receives the timeout. On `5fff5e1ba`, gate the old job, enqueue a successor and check the slot inside the timeout callback. The old worker can still own the slot at this point. A check that it has retired fails before the gate opens.

Retire the slot under the pool lock before publishing the timeout or starting a replacement. The successor must see fresh state and the old worker must never take another job. Let that worker finish its own cleanup once, even if the caller exits first. Test completion winning the race, multiple slots, cancellation and nested inline submission. Keep user code outside the pool lock and preserve orderly shutdown.

[Let another worker shut down a pool while the caller handles the timeout](../reviews/repros/alpha-workers/retire/main.fa). On `5fff5e1ba` and `dccd30143` the timeout fires and shutdown returns. A later unrelated worker reports a false deadlock at both levels instead of printing 43. Ordinary completion or beginning shutdown after the timeout prints 43. In a controlled overlap, shutdown tries to join a worker the timeout has already detached. The join fails. The worker count ends at −1. Require one owner for final release, including a replacement started while shutdown is pending, and a balanced count after both finish.

[Let the closer take ownership first](../reviews/repros/alpha-workers/retire-owned/main.fa). It removes a pool with an admitted job from a protected array and shuts down the local owner. This gives the same 101 on `5fff5e1ba` with one or two slots. Ordinary completion or delaying shutdown until after expiration gives 43. Keep this positive program even when the [borrowed shutdown](Require%20ownership%20to%20stop%20a%20borrowed%20handle.md) is refused.

Settle shutdown and replacement together. Shutdown can join only the stable remaining workers after all admitted work is drained and no slot transfer can still change that set. A replacement must have its slot before it can run. Test a queued successor completing before shutdown returns, cancellation during preparation, repeated and concurrent replacement, return racing retirement and final owner drop while the expired body remains blocked. Never make shutdown wait for the already expired body.

[Release the final owner from a cancelled replacement](../reviews/repros/alpha-workers/retire-replaced/main.fa). A captured mutex holds the pool. After the caller returns, the cancelled job finishes on the replacement worker. Its discarded result must print `discard 43` and release the expired job. On `5fff5e1ba` this runs cleanly at both levels. The proposed shutdown in `b8c58bab9` loses the destructor and the native checker reports 21 live blocks at both levels. The last release can occur on a thread that shutdown would otherwise wait for.

[Release on the original worker without a timeout](../reviews/repros/alpha-workers/retire-last-owner/main.fa). This already fails Valgrind at both levels on `5fff5e1ba`. On `b8c58bab9` it prints 1, `jobs 1` and 43 but reports 16 live blocks. Require safe final release from both original and replacement workers. Cover disposal of an unclaimed result, ordinary external shutdown, a later job and multiple slots without waiting for the releasing thread to join itself.

Keeping the mutex in the caller until after the job finishes makes both cases pass, as does awaiting the job in the original worker case. With final release on the worker, the original case still fails with two slots or an unexpired timeout. All five variations pass the standalone check. Use an explicit handoff in the regression suite so these properties do not depend on a particular scheduling delay.

[Let the expired worker hold the last owner](../reviews/repros/alpha-workers/retire-reverse/main.fa). Its discarded result releases the replacement. Both native levels on `5fff5e1ba` print `discard 43` then `received 43`. On `b8c58bab9` neither line appears and all four memory runs exit 102. Keeping an external owner until both finish restores both lines. Giving the replacement 17 independently also allows the discard. Preserve this dependency even after the releasing thread has lost its original slot.

Stopping after a worker start, detach or join failure must still show any output already produced before the specific stop message. A forced start failure on `b8c58bab9` reports 101 without the previous line of output at either optimization level. Preserve the existing [stop rules](../../documentation/values/errors.md).

[Let the running job close the pool it just took from a mutex](../reviews/repros/alpha-workers/self-shutdown/main.fa). The standalone checker accepts the transfer. With one or two slots on `5fff5e1ba`, all four runs print 1, `closing`, `closed` and 43. The new drain barrier in `b8c58bab9` waits forever at both levels, even with no other jobs. Closing a different pool works throughout.

[Use a timeout and wait for the final signal](../reviews/repros/alpha-workers/self-shutdown-timed/main.fa). On `5fff5e1ba` the job returns 43 on time and the caller receives `finished 43`. On `b8c58bab9` the job times out instead, then the caller stops with 101 even though the thread can still signal. Preserve the on-time result, final signal and orderly exit. Keep the [general wake-source problem](Keep%20native%20worker%20wake%20sources%20through%20cancellation.md) separate.

Separate the [storage lifetime](Keep%20native%20channel%20storage%20alive%20through%20wait%20withdrawal.md) from ordinary ownership. Closing admission and draining queued work must leave exactly one responsibility for final cleanup. A running job has left the queue. It can return from shutdown after the other work drains, with its own departure still owed. Do not mark the pool closed early or let a separate closer observe completion before the last departure. Check a queued successor, cancellation while draining, genuine expiry, an external observer and the last owner releasing its handle before or after a close request.

Check the [lifetime of native JIT code](Keep%20native%20JIT%20code%20alive%20through%20the%20last%20worker%20exit.md) separately when the entry returns before an expired body. A replacement can give the correct state even if the process later exits abnormally.

In the [settled method example](../reviews/repros/alpha-workers/expired-settled/application/main.fa), remove the final delay after shutdown. The standalone equivalent on `8cf0cddbc` reports ten outstanding blocks at exit under the native leak checker at both optimization levels. Keeping the caller alive allows the old worker to leave. Check final cleanup without delaying the caller for the expired computation. The count at early exit alone cannot establish a permanent leak. Also test [late effects after a wait](Stop%20expired%20native%20pool%20callbacks%20at%20a%20suspension%20point.md).
