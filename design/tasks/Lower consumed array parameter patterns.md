---
status: backlog
priority: Non classée
area: Ownership
tags:
  - collections
  - patterns
  - codegen
  - ownership
---

# Lower consumed array parameter patterns

**E3f follow-ups (2026-12-02).** (b) An item of an array a consumed parameter's pattern binds is a lowering refusal ("an item taken out of an array"), never reached today: an array pattern in a parameter can fail (`E-ERR-3`), so it binds only a rest. ((a), (c) and (d) are done: call-argument-ownership, 2026-12-02.)

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
