---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-4, native, tests]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Implement language level 4

Implement the native engine for levels 1 to 3 against the [shared IR](../intermediate-representation.md).

## When the level opens

Run the previously admitted source and IR programs on the native engine. Include the [stack](Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) limits.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
