---
status: backlog
priority: Non classée
area: Strings
tags:
  - data
  - strings
---

# Expose exact CString bytes

Standard library pass: provide a way to obtain exact bytes from an existing `CString`, with an explicit length/terminator contract. Today only a separate C binding returning `Pointer<Byte>` and `toArray(count)` provides that route; `CString.toString()` decodes with replacement.

[External text and bytes](../todo.md#External%20text%20and%20bytes)
