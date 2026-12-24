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

Generate [native units](../incremental-compilation.md#what-crosses-a-module-boundary) independently from validated IR. Link a multi-file program in different generation orders and check its startup, calls and destruction. Carry stable symbols and the target calling convention across units. [Caching these units](Reuse%20compilation%20results%20across%20edits.md) follows this level.

Apply the [target bounds](../../documentation/values/numbers.md#compatibility-with-javascript) when comparing results. For example, [a conversion from Int64](../../conformance/level-1/integers/wide-conversions.fa) can fail on JavaScript but always fits a native 64-bit `Integer`. Check the expected diagnostic and overflow policy for each target.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
