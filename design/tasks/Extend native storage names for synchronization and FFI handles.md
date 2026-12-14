---
status: backlog
priority: Non classée
milestone: next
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
