---
status: todo
priority: Non classée
milestone: alpha
area: Distribution
tags:
  - tests
  - codegen
  - tooling
  - distribution
depends-on:
  - "[[Automate compiler packaging and installation]]"
  - "[[Resolve bundled tools relative to the installation]]"
---

# Test relocated compiler archives on a clean host

Test a relocated archive on a clean host with the documented system prerequisites and no installed Bun or LLVM. Exercise default run, test and develop, native JIT, native linking and WebAssembly builds. Check the dependencies of the bundled tools as well as `fa`.

[Distribution decision for the first public alpha](../decisions.md#compiler-distribution)
