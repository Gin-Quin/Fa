---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - types
  - ownership
  - reactivity
---

# Release native reactive sources after structural conversion

**Natively, a structural conversion from a type with the reactive slot to one without keeps the source unfreed (since A17 step 1, state-field-source-in-object).** A view or a move can't be told apart there: a leak, never a freed node.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)
