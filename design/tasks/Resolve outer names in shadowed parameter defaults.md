---
status: backlog
priority: Non classée
area: Effects
tags:
  - javascript
  - effects
---

# Resolve outer names in shadowed parameter defaults

**A parameter's default naming an outer value shadowed by a later parameter.**
`let later = 7` then `function test = (value: Integer = later, later: Integer = 9): Integer => value`: `fa check` accepts (`find_name_use` sees the outer `later` at the declaration), the deferred check of the default resolves `later` to the later parameter, and Bun stops with `ReferenceError: Cannot access 'later' before initialization` (the JavaScript default sees the parameter). The analyzer could hide the later parameters while it checks the default (as the reverted `SymbolTable::hide` of `fcb0a94b`/`1a20aedc` did for a pattern's defaults), but the engines must then bind the outer value (JavaScript native defaults see the parameters). `check/functions.rs`, `fa-codegen-js`.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)
