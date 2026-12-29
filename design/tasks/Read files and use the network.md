---
status: done
priority: P2
milestone: alpha
area: Library
tags: [library, level-7, files, network]
ids: []
depends-on: ["[[Call C functions]]", "[[Read and write JSON]]"]
---

# Read files and use the network

[`std.fs`](../../documentation/operations/files.md) and [`std.http`](../../documentation/operations/http.md) on the targets [that have them](../../documentation/advanced/concurrency.md#blocking-calls-and-targets). The [design](../platform.md) explains how the library calls the platform.

Done when a server and a page of the same workspace share a type and exchange its values.
