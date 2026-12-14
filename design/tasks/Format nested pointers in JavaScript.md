---
status: backlog
priority: Non classée
area: Runtime
tags:
  - javascript
  - runtime
---

# Format nested pointers in JavaScript

**On JavaScript, a `Pointer` inside a printed value prints its address.**
A pointer is a plain number on JavaScript (`foreign.js`), which carries no marker: a field `block: Pointer<Block>?` filled by `malloc` prints `{ name = "block", block = 589225520 }` on Bun (changing from run to run), `{ name = "block", block = <Pointer> }` natively (`design/reviews/repros/print-not-data-engines/pointer-field-javascript.foreign.fa`). The JavaScript formatter would need the type (`formatter_code` of `codegen-js/src/generate/strings.rs` for a pointer type).

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)
