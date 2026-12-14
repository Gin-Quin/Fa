---
status: backlog
priority: Non classée
area: Generics
tags:
  - native
  - unions
  - generics
ids:
- WP10
---

# Construct native generic unions in generic code

**A generic union built in generic code, natively.**
A generic function that builds a member of a generic union (`function wrap = <Item>(item: Item): Array<Outcome<Item, String>> => [Outcome.Done(item)]`) is refused by the LLVM targets: "a generic type outside an instance is not supported by the native backend yet" (`codegen-llvm/src/lower/values.rs:354`), at the top level of the result as nested in it; the analyzer, compile-time evaluation and JavaScript run it. Fixture `types/3.11-generics/gn-union-parameter-nested-result-built.fa`, listed in the three `codegen-llvm/tests/expected-skips` files; the payload and layout of the member must come from the instance's substituted payloads.

[Generic follow-ups](../todo.md#Generic%20follow-ups)
