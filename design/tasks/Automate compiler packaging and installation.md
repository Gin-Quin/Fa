---
status: todo
priority: Non classée
milestone: alpha
area: Distribution
tags:
  - codegen
  - tooling
  - distribution
depends-on:
  - "[[Link the native helper with static LLVM]]"
  - "[[Keep LLVM out of the public command]]"
---

# Automate compiler packaging and installation

Package the compiler and bundled tools and automate installation, starting with Linux x86-64.

[Distribution decision for the first public alpha](../decisions.md#compiler-distribution)

Check required libraries and their versions for each executable and its transitive dependencies before committing an installation. A successful version command only tests the public command. An older library can still prevent native execution. A rejected installation must leave its destination available for retry.

Treat the parent directory name as data. Verify the same archive with spaces, a colon, words used in library diagnostics and a line break in that name. Each valid installation must still work after movement. Check the resulting file modes under inherited directory permissions and a restrictive umask.

Check both archive creation and installation with the same physical layout. Include a parent ending in a newline with no similarly named sibling, a relative name beginning with a dash and an alias of the parent. Placement and dependency classification must agree on the real directory. Preserve the final rename and check the same failure paths through the static build smoke.
