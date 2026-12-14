---
status: todo
priority: Non classée
area: Distribution
tags:
  - tooling
  - native
  - distribution
---

# Resolve bundled tools relative to the installation

Resolve bundled tools relative to the installation. Keep the existing helper lookup for development builds. Test that `fa version` and `fa check` work without the helper and that LLVM targets find the packaged `fa-native` outside the `PATH`.

[Compiler distribution](../todo.md#Compiler%20distribution) · [Decision](../decisions.md#compiler-distribution)
