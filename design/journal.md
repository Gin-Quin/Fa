# Journal

One entry per landing, the newest last.

## 2026-12-20 — A clean base

The compiler restarts from a clean base. The analyzer, the compile-time interpreter, both code generators, the command line and the language server left the trunk, with the benchmarks, the records of the previous implementation and its task notes. They stay in the history up to commit `bdd0f5c22`.

The parser, the formatter, the codebase scanner, the native options, the website and the documentation stay as they were. The test programs moved to [`conformance/legacy/`](../conformance/README.md), where each level will admit its own. The [decisions](decisions.md) keep what concerns the language.

The [compiler architecture](compiler-architecture.md) gives the new pipeline, its rules and the levels. The workspace passes 489 tests, and the website checks and build pass.
