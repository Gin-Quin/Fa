---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, concurrency, collections]
---

# Preserve runtime kinds in shared JavaScript payloads

On `1a904fba1` the [worker](../reviews/repros/alpha-transport/cross/application/Viewer.worker.fa) receives a [channel and mutex](../reviews/repros/alpha-transport/cross/application/main.fa). Each contains `1..5` as a member of an anonymous union. Native prints `1..5` twice. Bun and Node print the three record fields twice. The local [channel](../reviews/repros/alpha-transport/channel.fa) and [mutex](../reviews/repros/alpha-transport/mutex.fa) both work.

A shared handle can retain its identity while a value in its queue or cell loses its kind. Preserve the supported runtime kinds and data through a handle's transition to shared storage, subsequent reads and writes in either thread, and nested values. Exercise ordinary records with the same keys, collections and optional members. This is separate from the [worker message](Preserve%20Range%20across%20JavaScript%20worker%20messages.md) carrying the handle. The planned [binary representation](Transport%20binary%20Mutex%20and%20Channel%20payloads.md) remains beta work.
