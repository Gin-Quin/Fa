---
status: backlog
priority: Non classée
area: Runtime
tags:
  - javascript
  - concurrency
  - ownership
  - runtime
---

# Review shared identity in JavaScript worker copies

**On JavaScript, a value sent to or by a worker is copied as a tree (follow-up of js-worker-collections, 2026-12-10).**
`faShare` (`codegen-js/runtime/workers.js`) copies the arrays and plain objects it sends and rebuilds each runtime collection from its items, so two places holding the same object arrive as two objects. No sendable value shares a child today (stored `link` fields are `AN001`); when links land ("Worker copies preserve the cycles and shared children inside the complete owner", `documentation/advanced/concurrency.md`), `faShare` and `faRevive` keep a map of the objects already sent, and a link into a `FaValuePool` keeps its slot.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
