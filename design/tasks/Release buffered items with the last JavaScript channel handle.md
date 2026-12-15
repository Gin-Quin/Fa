---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, channels, concurrency]
depends-on:
  - "[[Drop JavaScript record tasks in the required order]]"
---

# Release buffered items with the last JavaScript channel handle

[Replace a channel](../reviews/repros/alpha-channels/replace.foreign.fa). The last owner must drop its undelivered item before printing `replace`. A surviving alias can still read it.

Keep buffered items available after [closure](../../documentation/advanced/concurrency.md#channels). A [closed channel with one unread item](../reviews/repros/alpha-channels/closed.foreign.fa) must print `drop buffered` at exit. Bun and Node omit it on `5fff5e1ba`. A successful read transfers that responsibility to the reader. Test last release after replacement, after aliasing and without closure. Distinguish the buffer from the input of a [pending or rejected send](Destroy%20undelivered%20channel%20items%20on%20JavaScript.md).
