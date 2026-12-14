---
status: backlog
priority: Non classée
milestone: next
area: Components
tags:
  - tests
  - codegen
  - ui
  - components
depends-on:
  - "[[Prototype component lowering in plain Fa]]"
  - "[[Parse component declarations and trees]]"
  - "[[Notify writes through collection element aliases]]"
  - "[[Notify writes through rebindable reactive aliases]]"
---

# Lower components and test rendered trees

**Analyzer**: lower a component to the existing forms; a test renderer that gives a text tree, on every target.

First address notification gaps for [collection element aliases and other element references](Notify%20writes%20through%20collection%20element%20aliases.md) and [rebindable aliases](Notify%20writes%20through%20rebindable%20reactive%20aliases.md). A simple `use` alias of a scalar `state` value already notifies on Bun and native (rechecked 2026-12-11), as do the implemented loop-element sources.

[Component design](../components.md) · Step 6 of 14 · Next [Implement dynamic component regions](Implement%20dynamic%20component%20regions.md)
