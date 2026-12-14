---
status: backlog
priority: Non classée
area: Performance
tags:
  - javascript
  - ownership
  - performance
---

# Flatten nested resource cleanup blocks on Bun

**Bun**: each resource local nests the rest of its block in a `try` (`scoped_watch_statement`, `codegen-js/src/generate/reactivity.rs`); at 4,000 nested `try` blocks the program stops with "stop: stack overflow" at run time (on the base too), and from about 5,000 Bun's minifier fails to parse the file ("Maximum call stack size exceeded", `fa build` exits 1; `--minify=false` writes it, and Bun then fails to load it). Natively the same function is one frame. A flat form on JavaScript (one `try` per block, the drops in reverse order of the locals declared so far, a counter of the locals declared) would lift both, but changes the generated code of every block that owns a resource. Generator: `design/reviews/repros/cleanup-2026-12-11b/resource-locals.py <count> resource|moved|plain`.

[4. Performance](../todo.md#4.%20Performance)
