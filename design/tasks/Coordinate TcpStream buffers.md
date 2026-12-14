---
status: backlog
priority: Non classée
area: Strings
tags:
  - data
  - strings
---

# Coordinate TcpStream buffers

**TcpStream buffers.** Coordinate the prelude, asynchronous runtime, both backends and fixtures to migrate read/write buffers from `Array<Byte>` to `Bytes`. Preserve byte counts, partial reads/writes and ownership; ordinary file I/O already uses Bytes.

[Standard library string follow-ups (lead, 2026-11-16)](../todo.md#Standard%20library%20string%20follow-ups%20%28lead,%202026-11-16%29)
