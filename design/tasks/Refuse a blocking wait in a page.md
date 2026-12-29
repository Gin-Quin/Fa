---
status: done
priority: P3
milestone: beta
area: Compiler
tags: [checker, web, tasks]
ids: []
depends-on: ["[[Implement components]]"]
---

# Refuse a blocking wait in a page

A blocking call that has to wait is [an error of the build](../../documentation/advanced/concurrency.md#blocking-calls-and-targets) for the target `web` (`CONC020`). A [check of the lowering](../lowering.md#blocking-calls-that-can-wait) follows the calls to `sleep` and shows the way.

`fa check` read a file without a package as a page, so it would have refused a `sleep` that `fa run` accepts. It now does so only for a file that exports a component.

The [network](Read%20files%20and%20use%20the%20network.md) needs the same check on every JavaScript target.
