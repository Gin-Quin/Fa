---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - checks
  - javascript
  - native
---

# Extend multi-file analyzer cases to other engines

**The multi-file analyzer cases run only on Bun and native (E2 review, 2026-11-25).**
`packages/cli/tests/packages.rs` `multi_file_cases` runs the `-- file:` cases with `fa run --target=bun` and, with LLVM, natively; not on Node, web, nor at compile time (`packages/analyzer/tests/cases.rs` checks single files only). E2's four two-file `value-semantics/transfer-*.fa` cases were checked by hand on Node and web. Acceptance: the same cases built with `fa build --target=node|web` and run, with the Node/web ratchets, and at compile time.

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)
