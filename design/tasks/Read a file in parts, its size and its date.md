---
status: backlog
priority: P3
milestone: next
area: Library
tags: [library, files]
ids: []
depends-on: []
---

# Read a file in parts, its size and its date

[`std.fs`](../../documentation/operations/files.md) only reads a whole file, and says nothing of its size nor of its last change. So a program has to read a file to know that it is too large, and can't read only the first line of a log or the end of an archive.

The compiler in Fa met it twice: its cache measures its results by adding what it wrote itself, and a result whose first bytes say that it is out of date is read to the end.

## Acceptance

- A program knows the size and the date of the last change of a path, with the same errors as the other functions of `File`.
- It reads a range of bytes, and a large file piece by piece, without having all of it in memory.
