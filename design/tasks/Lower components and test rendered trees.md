---
status: backlog
priority: Non classée
area: Components
tags:
  - tests
  - codegen
  - ui
  - components
---

# Lower components and test rendered trees

**Analyzer**: lower a component to the existing forms; a test renderer that gives a text tree, on every target.

First address notification gaps for [collection element aliases](Notify%20writes%20through%20collection%20element%20aliases.md), [rebindable aliases](Notify%20writes%20through%20rebindable%20reactive%20aliases.md) and [other element references](Track%20reactive%20sources%20for%20other%20element%20references.md). A simple `use` alias of a scalar `state` value already notifies on Bun and native (rechecked 2026-12-11), as do the implemented loop-element sources.

[Components (decided 2026-12-03, not started)](../todo.md#Components%20%28decided%202026-12-03,%20not%20started%29) · [Component design](../components.md)
