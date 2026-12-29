---
status: backlog
priority: P3
milestone: beta
area: Library
tags: [library, files, native]
ids: []
depends-on: ["[[Read files and use the network]]"]
---

# Read files without keeping the thread

The functions of [`std.fs`](../../documentation/operations/files.md) are `async`, but keep the thread until the system answers. A server that reads a large file answers to nobody else in the meantime. See the [design](../platform.md).

A native client also keeps the thread while the system looks for the address of a host, whatever its `timeout`.

On native, the threads of the last step of [level 7](Implement%20language%20level%207.md) can do this work. Bun has `node:fs/promises`.

Done when a server answers to a client while it reads a large file for another one.
