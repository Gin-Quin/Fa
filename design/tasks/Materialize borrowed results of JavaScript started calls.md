---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Reject reference results in async function types]]", "[[Reject moves from borrowed results of started calls]]"]
tags: [tasks, javascript, references, ownership, concurrency]
---

# Materialize borrowed results of JavaScript started calls

[Start a function returning an array element](../reviews/repros/alpha-collection/start-reference-value.fa) and change `read` to `first`. Bun and Node at `ccb851328` fail when joining the direct call. With a stored callee a successful String join returns the array instead of `one`. A singleton Integer array can hide the difference when printed. Require 43 for the joined value plus one, and test String equality, two indices and an unrelated reference call immediately before the start.

A [started call](../../documentation/advanced/concurrency.md#tasks) produces a task containing the data value. If the synchronous function [returns a reference](../../documentation/advanced/owned-references.md#returning-a-reference), read the value while the owner is live. Keep the owner available until the read finishes. Never read a payload on failure. Preserve the reference behavior of ordinary calls.

Use named and immediate waits, cancellation, blocking calls, success and failure, stored and direct callees, mutable data after join and cleanup of unclaimed results. Check Bun, Node and web output. Compare the [native case](Materialize%20borrowed%20results%20of%20native%20started%20calls.md).
