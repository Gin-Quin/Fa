---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, unions]
depends-on:
  - "[[Preserve deeply nested JavaScript worker values]]"
  - "[[Preserve JavaScript references to a replaced union value]]"
---

# Preserve Range across JavaScript worker messages

In [the predicate example](../reviews/repros/alpha-record-test/worker/application/Reader.worker.fa), a worker receives a range beside a record with a `start` field. Native prints `true`. With [concrete record tests](Distinguish%20records%20from%20other%20JavaScript%20union%20members.md), Bun prints `false`. Structured cloning strips the `FaRange` prototype and `faRevive` does not restore it.

On unmodified `1a904fba1` the [printing example](../reviews/repros/alpha-record-test/print/application/main.fa) prints `1..5` locally. In both directions a range stored in a union prints as a record with `start`, `end` and `includesEnd` on Bun and as `1..5` on native. An ordinary record must continue to print as a record.

Preserve the runtime kind of a range through worker transport in both directions. Check both union alternatives, including nested values and a record with the same keys as a range.

Check replacement of an existing range in worker state with a record that has exactly the same fields. Reading the stored field must give the record, equal to the input. Preserving the initial range exposes an assignment that keeps the old kind. Resolve [replacement](Preserve%20JavaScript%20references%20to%20a%20replaced%20union%20value.md) before changing transport.
