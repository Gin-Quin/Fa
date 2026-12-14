---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - javascript
  - ownership
---

# Move resources from defaulted native parameters

**A defaulted parameter holding a resource can't move out natively.**
`function identity = (owner: Owner = make(9)): Owner => owner` with `Owner = { task, handle }`: Bun, Node and web print `1`, `closed 1`; the LLVM targets refuse it ("a resource moved out of this place is not supported by the native backend yet", `design/reviews/repros/call-argument-ownership/transfer-default.foreign.fa`). The slot of a parameter with a default is owned through `own_flagged` (`receive_arguments`), which doesn't publish the owner and field flags `own_local` gives a moved local; it should, with the presence flag as its initial state.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
