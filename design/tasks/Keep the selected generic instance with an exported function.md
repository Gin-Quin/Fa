---
status: todo
priority: P2
milestone: alpha
area: Generics
tags: [generics, modules, ownership, calls]
depends-on: ["[[Preserve written callback argument types across instantiation]]"]
---

# Keep the selected generic instance with an exported function

Export two closures returned by the same imported generic factory. It returns `() => value.describe()`. Use two types with equal fields and distinct methods. Each export needs the producer, ordered type bindings, written origins and selected methods after the provider is released. The current call facts lose that association on export.

Swap the two initializers without changing their signatures. Check the method keys and invalidate affected importers through forwarding exports. An opaque return establishes no producer or ownership. Preserve reuse when unrelated names are interned differently.
