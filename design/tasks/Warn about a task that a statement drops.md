---
status: backlog
priority: P3
milestone: beta
area: Library
tags: [library, concurrency, diagnostics]
ids: []
depends-on: ["[[Read files and use the network]]"]
---

# Warn about a task that a statement drops

A call that returns a `Task` and stands alone as a statement destroys this task at once, which cancels it: `add("text")` does nothing when `add` is `function add = (text) => start do { … }`. The rule is [documented](../../documentation/advanced/concurrency.md#tasks), but nothing says it to the person who writes the call.

Found on 29 December 2026 while writing the test of a page and a server.

Done when the checker reports the statement, and says to `await` the task or to `start` the call.
