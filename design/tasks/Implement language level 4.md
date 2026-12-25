---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, levels, level-4, native, tests]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Implement language level 4

**Completed on 26 December 2026** · [Verification](../journal.md#level-4-complete) · [Design](../native-code.md)

The programs and projects of [levels 0 to 3](../compiler-architecture.md#language-levels) run in native code, compiled through LLVM from the [IR](../intermediate-representation.md) that the interpreter and the JavaScript generator read.

```sh
cargo run -p fa -- run --target=native conformance/modules/level-3/cleanup/main.fa
cargo run -p fa -- build --target=native conformance/modules/level-3/cleanup/main.fa
```

## Implementation by feature

| Area | Task records |
| --- | --- |
| Numbers | [Integers](Compute%20with%20integers%20natively.md) · [floats and percentages](Compute%20with%20floats%20and%20percentages%20natively.md) · [big integers](Compute%20with%20big%20integers%20natively.md) |
| Values | [Comparison and printing](Compare%20and%20print%20every%20value%20natively.md) · [strings](Run%20the%20string%20operations%20natively.md) · [recursive values](Store%20recursive%20values%20natively.md) |
| Collections | [Arrays and bytes](Store%20arrays%20and%20bytes%20natively.md) · [sets and maps](Look%20up%20sets%20and%20maps%20natively.md) · [growing arrays](Store%20growing%20arrays%20natively.md) |
| Ownership | [Places](Borrow%20and%20move%20places%20natively.md) · [function values](Call%20function%20values%20natively.md) · [destruction](Destroy%20values%20natively.md) |
| Programs | [Command line](Compile%20native%20programs%20from%20the%20command%20line.md) · [module values and tests](Share%20module%20values%20and%20run%20tests%20natively.md) · [one unit per file](Generate%20native%20units%20independently.md) |
| Review | [Checks of the whole engine](Review%20the%20native%20engine.md) |

## Verification

- Every program runs [without and with optimization](../../packages/driver/tests/conformance.rs). The IR programs also run with a [runtime that finds leaks](../native-code.md#7-the-runtime).
- The [stack](Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) limits stop a native program with the message of the other engines.
- [Units generated separately](../../packages/codegen-native/tests/corpus.rs) and linked in several orders start, call and destroy alike.
- Run the [component checks](../compiler-architecture.md#tests-by-component) and `just test`. Use `just tasks list --tag level-4 --status done` for the complete task history.

[Incremental builds](Reuse%20compilation%20results%20across%20edits.md) come next.
