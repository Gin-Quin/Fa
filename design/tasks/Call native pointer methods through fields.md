---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - calls
  - types
  - ownership
---

# Call native pointer methods through fields

**Native: a pointer method through a field is refused.**
`mesh.vertices.read()` and `mesh.vertices.free()`, where `vertices` is a `Pointer` field of a `CStruct`, stop native compilation with "this pointer method is not supported by the native backend yet" (`pointer_method` in `codegen-llvm/src/lower/foreign.rs`); a pointer in a local works, and Bun runs both. This is the natural shape of a resource owning a C value (`function destroy = (self) => self.mesh.vertices.free()`). Program: `design/reviews/repros/cstruct-destroy/pointer-field-method.foreign.fa` (Bun prints `2`).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
