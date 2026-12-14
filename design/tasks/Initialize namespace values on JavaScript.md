---
status: backlog
priority: P2
milestone: alpha
area: JavaScript
tags: [javascript, collections, modules]
---

# Initialize namespace values on JavaScript

A [helper reading a namespace collection](../reviews/repros/alpha-namespace/read.fa) should print `3` then `0` across a clear. On `1a904fba1` Bun throws because `store$numbers` is undefined. [Accessing an immutable collection directly](../reviews/repros/alpha-namespace/let-list-direct.fa) also fails. An [initializer reading a sibling](../reviews/repros/alpha-namespace/explicit.fa) prints `undefined` instead of `3`. Native returns the expected values in all three.

Initialize reachable members with their dependencies exactly once before use. Check mutable and immutable values, aliases, scalars, arrays and records. Preserve the analyzer’s `REF023` for [a later invalidation](../reviews/repros/module-references/h08-namespace.fa). The [separate native problem](Lower%20references%20declared%20in%20namespaces%20on%20LLVM.md) occurs even with a scalar reference.

A function-local namespace has the same failure on Bun. In the [key-loop example](../reviews/repros/alpha-keys/namespace-in-loop.fa), use `12` for the member default. Even outside the loop, declaring the namespace in a function and reading `box.n` gives a `ReferenceError` on Bun and prints 12 on native.
