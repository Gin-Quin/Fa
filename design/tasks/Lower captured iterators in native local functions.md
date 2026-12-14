---
status: backlog
priority: Non classée
area: Closures
tags:
  - native
  - collections
  - codegen
  - closures
ids:
- '24'
---

# Lower captured iterators in native local functions

**Native local closures.**
The LLVM backend doesn't lower an `Iterator<Integer>` value captured by a local function ("values of type `Iterator<Integer>`"). Fixture: `packages/analyzer/tests/cases/review/local-function-body-captures-unlowered-valid.fa` (`-- prints: 5 1 3` on Bun, Node and web), listed in the three `packages/codegen-llvm/tests/expected-skips` files: remove the entries when it lowers (found by task `local-captures`, a trunk gap; a local function calling another one that captures lowers since task 44, `captured-local-function-calls.fa`).

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)
