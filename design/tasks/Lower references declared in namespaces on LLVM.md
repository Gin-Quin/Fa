---
status: backlog
priority: P2
milestone: alpha
area: References
tags: [native, references, collections, modules]
---

# Lower references declared in namespaces on LLVM

A [namespace alias](../reviews/repros/alpha-namespace/local.fa) of a collection lookup checks but cannot run natively. The [same failure with a scalar](../reviews/repros/alpha-namespace/mutable-integer-alias.fa) rules out an issue specific to lookups. Native on `1a904fba1` rejects both as values of type `Unknown`. Each should print `1`. A direct read of the original namespace member works.

Check aliases of immutable and mutable members, fields, lookup hits and misses. A reference must still designate its original place after a legal update. Preserve `REF023` on [the historical invalidation](../reviews/repros/module-references/h09-namespace-outside.fa). See also [JavaScript initialization](Initialize%20namespace%20values%20on%20JavaScript.md).
