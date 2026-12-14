---
status: backlog
priority: Non classée
area: Performance
tags:
  - ownership
  - checks
  - javascript
  - performance
---

# Reduce checker cost for moved resource locals

js-resource-locals-linear made the JavaScript generator linear in a function's resource locals (debug build: 1,500, 3,000, 6,000 locals given to a borrowing call: `fa build --target=bun --minify=false` 0.21, 0.41, 0.82 s, base 0.58, 1.20 s and a stack overflow at 5,000). **The analyzer**: with each local also pushed into an array (moved), `fa check` alone takes 1.23 s at 3,000 and 3.60 s at 6,000 (2.9 times per doubling), the generator then adds 0.1 s. Generator: `design/reviews/repros/cleanup-2026-12-11b/resource-locals.py <count> resource|moved|plain`.

[4. Performance](../todo.md#4.%20Performance)
