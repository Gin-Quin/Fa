---
status: backlog
priority: P3
milestone: beta
area: Compiler
tags: [checker, web, tasks]
ids: []
depends-on: ["[[Implement components]]"]
---

# Refuse a blocking wait in a page

A blocking call that has to wait is [an error of the build](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) for a target that can't wait. For `web`, the program is accepted and `$pause` stops the page with a message.

The checker knows the calls of each function. It should follow them from each blocking call to `sleep`, and show the chain as the documentation does. The network of level 7 needs the same check on every JavaScript target.
