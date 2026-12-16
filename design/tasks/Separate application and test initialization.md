---
status: blocked
priority: P1
milestone: alpha
area: Modules
tags: [modules, tests, javascript, native, cli]
depends-on: ["[[Refresh program diagnostics after a module edit]]", "[[Carry the destructor reads of a folded field default across files]]"]
---

# Separate application and test initialization

Build this [package](../reviews/repros/alpha-drops/test-roots/package.fa). The [application](../reviews/repros/alpha-drops/test-roots/application/main.fa) prints `app initializer` then `entry 42`. Only [a test](../reviews/repros/alpha-drops/test-roots/library/value.test.fa) uses the [library value](../reviews/repros/alpha-drops/test-roots/library/probe.fa). On `a5756760d` both checks accept the package. Bun, Node and web builds print an extra `test initializer` before the entry output. Native O0 and O3 give the expected result.

Run `fa test . --target=bun` and `FA_JIT=0 fa test . --target=native` in the package. Require `test initializer` then `test body 37`. Both print an extra `app initializer` first. Removing the application restores the expected test output. Removing the test restores the expected application output.

Use the [initialization roots](../../documentation/architecture/modules.md#module-level-values-and-initialization) of the program being run. Keep package checking complete and [fresh bindings for each test](../../documentation/architecture/testing.md#how-tests-run). Compare two tests with separate dependencies in the same and separate files, shared dependencies and an unused declaration. Check initialization and reverse cleanup on all supported targets.
