---
status: backlog
priority: Non classée
milestone: beta
area: Strings
tags:
  - data
  - strings
---

# Coordinate TcpStream buffers

**TcpStream buffers.** Coordinate the prelude, asynchronous runtime, both backends and fixtures to migrate read/write buffers from `Array<Byte>` to `Bytes`. Preserve byte counts, partial reads/writes and ownership; ordinary file I/O already uses Bytes.
