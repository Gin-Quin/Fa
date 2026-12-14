---
status: backlog
priority: Non classée
area: Generics
tags:
  - types
  - unions
  - checks
  - generics
ids:
- WP10
---

# Accept bare generic union members against instances

**A bare member of a generic union against an instance.**
`let empty: Box<Float> = Box.Empty` is refused (`E-TYPE-1`: "a `Box.Empty` is not accepted where a `Box<Float>` is expected"), while `Box.Full(2)` is accepted: the call path of `check/calls.rs` binds the union's parameters from the expected type, the bare member has no such path. The member should be instantiated by the expected type like a call with no data.

[Generic follow-ups](../todo.md#Generic%20follow-ups)
