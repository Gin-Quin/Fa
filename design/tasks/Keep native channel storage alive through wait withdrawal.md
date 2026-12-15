---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, ownership, channels]
depends-on: ["[[Unlink a cancelled native wake exactly once]]"]
---

# Keep native channel storage alive through wait withdrawal

After a send or receive registers a wait, the waiter can still need the old queue and its lock during cancellation. Removing the waiter from the queue, matching it or closing the channel can precede this last use. See the [replacement cases](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md). The reader and writer both fail the native memory checks at both optimization levels. The original programs pass when another handle survives.

Keep the storage available until each registered waiter has finished with it. Protect cleanup itself until the last ordinary owner's destruction finishes, including recursive cancellation of [a writer in its own queue](../reviews/repros/alpha-workers/channel-replacement/owns-writer.foreign.fa) or [a pair of crossed writers](../reviews/repros/alpha-workers/channel-replacement/pair-replace.foreign.fa). The wait must not prevent destruction of those owners. Preserve order and exactly one drop per item. A remote notification still in progress must not prevent a receiver from resuming.

Test matched and still queued cancellation, close, early unlink before destruction, another owner, draining, release on module exit and both orders of the crossed case. Verify the same behavior on ordinary and budgeted resumes. Require clean native leak and Valgrind checks at both levels, with no change to publication or deadlock detection. Cover the [earlier selection boundary](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md) separately.

At `70d392588` the waiting reader and writer and the crossed writers still print the expected lines but fail Valgrind at both native optimization levels. The same holds with the release order reversed or both channels closed just before replacement. Draining the two tasks first or resuming after closure passes both levels. Recheck the sole owner, outstanding temporary and second-handle controls along with the ordinary waits.
