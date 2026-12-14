---
status: backlog
priority: Non classée
area: Collections
tags:
  - native
  - collections
---

# Improve native composite key hashing

**Native composite-key hash discrimination.**
Named unions currently hash only their tag and growing/table/pool representations use conservative collision hashes, making insertion quadratic when items collide. Reviewer measurements for named-union items: native O3 takes 0.59 s for 20,000 and 4.40 s for 40,000; Bun takes 0.19 s including compilation. Prioritize content hashes for these shapes, preserving unordered Set/Map content and recursive SameValueZero consistency, and measure collision-heavy workloads. Correctness coverage is in `collections/set-standard-*.fa`.

[Patterns, native collections and arithmetic](../todo.md#Patterns,%20native%20collections%20and%20arithmetic)
