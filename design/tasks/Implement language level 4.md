---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-4, native, tests]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Implement language level 4

Implement the native engine for levels 1 to 3 against the [shared IR](../intermediate-representation.md).

The owner opened the level on 2026-12-25 and confirmed LLVM. The [design](../native-code.md) comes first, then one task per part of the engine:

| Task |
| --- |
| [Compute with integers natively](Compute%20with%20integers%20natively.md) |
| [Compute with floats and percentages natively](Compute%20with%20floats%20and%20percentages%20natively.md) |
| [Compute with big integers natively](Compute%20with%20big%20integers%20natively.md) |
| [Compare and print every value natively](Compare%20and%20print%20every%20value%20natively.md) |
| [Run the string operations natively](Run%20the%20string%20operations%20natively.md) |
| [Store arrays and bytes natively](Store%20arrays%20and%20bytes%20natively.md) |
| [Compile native programs from the command line](Compile%20native%20programs%20from%20the%20command%20line.md) |
| [Call function values natively](Call%20function%20values%20natively.md) |
| [Look up sets and maps natively](Look%20up%20sets%20and%20maps%20natively.md) |
| [Share module values and run tests natively](Share%20module%20values%20and%20run%20tests%20natively.md) |
| [Borrow and move places natively](Borrow%20and%20move%20places%20natively.md) |
| [Store recursive values natively](Store%20recursive%20values%20natively.md) |
| [Store growing arrays natively](Store%20growing%20arrays%20natively.md) |
| [Destroy values natively](Destroy%20values%20natively.md) |
| [Generate native units independently](Generate%20native%20units%20independently.md) |
| [Review the native engine](Review%20the%20native%20engine.md) |

## Requirements

Run the previously admitted source and IR programs on the native engine. Include the [stack](Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) limits.

Generate [native units](../incremental-compilation.md#what-crosses-a-module-boundary) independently from validated IR. Link a multi-file program in different generation orders and check its startup, calls and destruction. Carry stable symbols and the target calling convention across units. [Caching these units](Reuse%20compilation%20results%20across%20edits.md) follows this level.

Apply the [target bounds](../../documentation/values/numbers.md#compatibility-with-javascript) when comparing results. For example, [a conversion from Int64](../../conformance/level-1/integers/wide-conversions.fa) can fail on JavaScript but always fits a native 64-bit `Integer`. Check the expected diagnostic and overflow policy for each target.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.
