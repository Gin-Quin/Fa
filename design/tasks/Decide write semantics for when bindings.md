---
status: backlog
priority: Non classée
area: Language
tags:
  - patterns
  - concurrency
  - language
---

# Decide write semantics for when bindings

**Does a write through a `when … as` binding write its subject? (language question; task 45, 2026-12-02).**
Since task 45 a binding of a place designates it, as a `use` does, but a write through it keeps the trunk's refusal (`circle.radius = 3` is `E-DECL-4`): the write sites ask `writes_through` (`check/references.rs`), the predicate minus `when` bindings. If the answer is yes, `writes_through` is deleted and the engines write the subject (`references/when-binding-writes.fa` changes).

[References held across operations](../todo.md#References%20held%20across%20operations)
