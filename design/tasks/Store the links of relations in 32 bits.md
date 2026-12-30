---
status: backlog
priority: P4
milestone: beta
area: Compiler
tags: [compiler, native, relations, performance]
ids: []
---

# Store the links of relations in 32 bits

In native code, each link of a [relation](../relations.md) takes 8 bytes. A tree of 4 million nodes with two children takes 83 MB, of which 67 MB are links.

Store them as `Int32` in the [library](../../packages/std/library/relations.fa). A linked pool then holds at most 2,147,483,647 elements: stop the program with a clear message before the first link beyond this limit.
