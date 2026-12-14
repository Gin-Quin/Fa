---
status: backlog
priority: Non classée
area: Links
tags:
  - native
  - collections
  - links
---

# Extend native storage names for synchronization and FFI handles

Native storage facts remain conservative for types containing synchronization
or FFI handles whose stable names are not yet defined (`Sync`, `Pointer`,
`CString`, `CArray`). Extend that naming format in a separate reviewed change,
with cache-version invalidation; physical layout equality already uses canonical
types and must not be replaced by fact-name equality.

[Contained links (adopted, 2026-11-16)](../todo.md#Contained%20links%20%28adopted,%202026-11-16%29)
