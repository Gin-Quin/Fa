---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags: [native, reactivity, tests]
---

# Flush native module watches when the entry returns

In [test-module-held](../reviews/repros/native-element-subscription-stop/review-1/test-module-held/), run the application with `fa run --target=native .`. The library's surviving watch misses the last notification. On `1a904fba1` Bun prints `other 3` after `end 3`. Native stops at `end 3` in the JIT and linked builds at `-O0` and `-O3`.

Removing the test file changes nothing. Removing the explicit stop loses both updates on native. Inserting a final `await Task.yield()` into an async entry restores the notification. Apply [the end-of-entry flush](../../documentation/advanced/reactivity.md) after local cleanup and before module teardown. Check normal and error exits, synchronous and asynchronous entries, modules in one or several files, and explicit stop. Preserve [single initialization](Initialize%20native%20held%20watches%20only%20once.md).
