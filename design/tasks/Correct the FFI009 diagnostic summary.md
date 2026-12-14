---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - checks
  - diagnostics
---

# Correct the FFI009 diagnostic summary

**The summary of `FFI009` (`packages/analyzer/src/diagnostics/codes/advanced.rs`) lists `CArray` without its condition.** Since that task a `CArray` is a C type only when its items own no storage; the summary is in tooling-leftovers' area during wave K: add "of items owning no storage" after it lands.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)
