---
status: backlog
priority: P2
milestone: alpha
area: Library
tags: [library, level-7, files, network]
ids: []
depends-on: ["[[Call C functions]]", "[[Read and write JSON]]"]
---

# Read files and use the network

`std.fs` and `std.http` on the targets [that have them](../../documentation/advanced/concurrency.md#blocking-calls-and-targets). The library calls the platform: C functions in native code, JavaScript elsewhere, as the [renderer of a page](../components.md#315-the-base-components-are-a-package-in-fa) does.

Done when a server and a page of the same workspace share a type and exchange its values.
