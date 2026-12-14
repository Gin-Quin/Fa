---
status: backlog
priority: Non classée
milestone: next
area: Links
tags:
  - concurrency
  - strings
  - collections
  - links
  - javascript
  - ownership
  - runtime
depends-on:
  - "[[Implement direct object links on JavaScript]]"
  - "[[Relink owned pools on copy and move]]"
---

# Handle link boundaries in reflection JSON and workers

Handle link boundaries in reflection JSON and workers. Follow [pool links](../pool-links.md#implementation-and-evidence), slice 7.

Preserve cycles and shared children when sending and receiving a complete linked owner.

**On JavaScript, a value sent to or by a worker is copied as a tree (follow-up of js-worker-collections, 2026-12-10).**
`faShare` (`codegen-js/runtime/workers.js`) copies the arrays and plain objects it sends and rebuilds each runtime collection from its items, so two places holding the same object arrive as two objects. No sendable value shares a child today (stored `link` fields are `AN001`); when links land ("Worker copies preserve the cycles and shared children inside the complete owner", `documentation/advanced/concurrency.md`), `faShare` and `faRevive` keep a map of the objects already sent, and a link into a `FaValuePool` keeps its slot.
