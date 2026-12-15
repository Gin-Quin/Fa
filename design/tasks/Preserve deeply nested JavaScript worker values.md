---
status: done
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, recursion, concurrency]
---

# Preserve deeply nested JavaScript worker values

The [main thread](../reviews/repros/alpha-transport/deep/application/main.fa) sends [linked records](../reviews/repros/alpha-transport/deep/application/Link.fa) to a [worker](../reviews/repros/alpha-transport/deep/application/Counter.worker.fa). On `1a904fba1` native prints `1` then `41`. Bun and Node print `1` and stop with code 101 because the nested atomic has lost its methods.

Both sides of the message must visit the whole supported value. Stopping at an arbitrary depth loses the sharing and runtime kinds of descendants. Check arguments and results, including changes visible through shared handles, repeated children, nested records and collections. Keep the existing rules for unsupported values and links.

A message needs to distinguish runtime metadata from data at every level. An ordinary parsed record can contain `$faShared = "channel"` or a `share` property. It must remain an ordinary record, never be revived as a channel or have a user method called. Exercise records inside the same message as real handles. Check snapshots, repeated sends, map keys and values, bytes, pools and a deep runtime round trip.
