---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, modules, checker, driver, tests]
ids: []
depends-on: ["[[Define incremental compilation boundaries]]"]
---

# Require explicit module paths

## Result

The [lookup rules](../../documentation/architecture/modules.md#name-lookup) apply to standalone files, packages, scripts, tests and configuration helpers. A bare identifier resolves within the file and then in the prelude. Module aliases preserve the selected declaration and its access rights.

The [conformance cases](../../conformance/modules/level-2/explicit-paths/) and [CLI tests](../../packages/cli/tests/command/module_paths.rs) cover grouped folders, shared storage, dependencies and missing members. The [clean build comparisons](../incremental-compilation.md#clean-build-comparisons) now check that deleting a neighbor cannot redirect a path. See the [verification record](../journal.md#explicit-module-paths).

[Level 3](Implement%20language%20level%203.md) can distinguish a module alias from a reference to a place and use the original declaration to identify an owner across files.
