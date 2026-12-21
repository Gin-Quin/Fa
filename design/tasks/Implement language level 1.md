---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, levels, level-1]
ids: []
depends-on:
  - "[[Run the conformance programs of level 0 on every engine]]"
  - "[[Loop over optional values with while let]]"
  - "[[Support string slices]]"
  - "[[Implement Fields and flag membership]]"
  - "[[Implement inline arrays]]"
  - "[[Support exact 64-bit and 128-bit integers]]"
  - "[[Run test blocks with fa test]]"
  - "[[Decide when to support BigInt and Percentage]]"
  - "[[Decide the level for default arguments]]"
  - "[[Decide the scope of is in]]"
  - "[[Distinguish release and development overflow checks]]"
  - "[[Check named arguments and defaults on direct calls]]"
  - "[[Check membership in arrays]]"
  - "[[Implement arbitrary precision integers]]"
  - "[[Implement percentages]]"
  - "[[Complete built-in numeric operations]]"
  - "[[Resolve jumps and Never calls in operands]]"
  - "[[Distinguish anonymous object alternatives]]"
  - "[[Check integer literal types and disjoint ranges]]"
  - "[[Check literal members and pattern bindings]]"
  - "[[Construct and search arrays and strings]]"
  - "[[Enumerate and parse enumeration members]]"
  - "[[Use constant integer bounds and tuple positions]]"
  - "[[Order and sum arrays without callbacks]]"
  - "[[Transform UTF-16 strings]]"
  - "[[Implement growing arrays]]"
  - "[[Implement Bytes and UTF-8 conversion]]"
  - "[[Narrow local field paths]]"
  - "[[Review the level 1 implementation notes]]"
---

# Implement language level 1

Level 1 is in progress. This note tracks the **close of the level**. Each linked task owns its status, direct prerequisites and acceptance criteria. The [journal](../journal.md) records what reached `main`.

```sh
just tasks list --tag level-1 --status todo
just tasks list --tag level-1 --status blocked
just tasks read --tag integration --priority P1
```

## Integration order

All five review branches are integrated. The links below retain the original commit references, review cases and integration results.

| Slice | Review | Boundary to check |
| --- | --- | --- |
| 18b2 | [Integrate array writes](Integrate%20array%20writes.md) | The 21 December index already contained the patch |
| 15b2 | [Integrate catch handlers](Integrate%20catch%20handlers.md) | A handler and an array literal can share a destination |
| 6c3 | [Integrate numeric constants and float methods](Integrate%20numeric%20constants%20and%20float%20methods.md) | Member lookup also handles array length |
| 20a | [Integrate array operations in the IR and engines](Integrate%20array%20operations%20in%20the%20IR%20and%20engines.md) | Copies, memory accounting and shared IR operations |
| 22a | [Integrate UTF-16 strings in the IR and engines](Integrate%20UTF-16%20strings%20in%20the%20IR%20and%20engines.md) | String and array lengths share an operation |

The [contracts draft](Reconcile%20the%20contracts%20documentation%20with%20the%20checker.md) can be reviewed independently of the compiler integrations.

## Slices

| Slice | Work | First example or question |
| --- | --- | --- |
| 15b3 | [Define Error and the built-in error types](Define%20Error%20and%20the%20built-in%20error%20types.md) | Narrow an error and print its payload |
| 16 | [Handle failing integer operations and conversions](Handle%20failing%20integer%20operations%20and%20conversions.md) | Catch division by an unknown divisor |
| 18b3 | [Handle unproven array indices and get](Handle%20unproven%20array%20indices%20and%20get.md) | An uncertain read can throw or return an optional |
| 19 | [Iterate over arrays with for](Iterate%20over%20arrays%20with%20for.md) | Write through a mutable loop variable |
| 20b | [Check and lower array methods](Check%20and%20lower%20array%20methods.md) | Track the length after insertion and removal |
| 20b | [Loop over optional values with while let](Loop%20over%20optional%20values%20with%20while%20let.md) | Stop at the first `none` |
| 21 | [Support Range values](Support%20Range%20values.md) | Pass an open interval to a function |
| 20b | [Check and lower array slices](Check%20and%20lower%20array%20slices.md) | Mutate a slice independently of its source |
| 22b | [Check string indexing and iteration](Check%20string%20indexing%20and%20iteration.md) | Visit a surrogate pair in one iteration |
| 22c | [Support string slices](Support%20string%20slices.md) | Cut and rejoin a surrogate pair |
| 23 | [Implement Fields and flag membership](Implement%20Fields%20and%20flag%20membership.md) | Test one flag in a set |
| 24 | [Implement inline arrays](Implement%20inline%20arrays.md) | A failed push preserves every item |
| 25 | [Support exact 64-bit and 128-bit integers](Support%20exact%2064-bit%20and%20128-bit%20integers.md) | Convert an explicit `Int64` to `Integer` on JavaScript |
| 26 | [Run test blocks with fa test](Run%20test%20blocks%20with%20fa%20test.md) | Run a failing assertion in a test file |
| 5b | [Resolve jumps and Never calls in operands](Resolve%20jumps%20and%20Never%20calls%20in%20operands.md) | What happens after `value ?? return`? |
| Driver | [Distinguish release and development overflow checks](Distinguish%20release%20and%20development%20overflow%20checks.md) | Compare a possible overflow under both policies |

## Scope decisions

The [checker design](../checker.md#scope-of-level-1) records the level and the first example for each family.

| Implementation | Decision |
| --- | --- |
| [Array membership](Check%20membership%20in%20arrays.md) | [Scope of `is in`](Decide%20the%20scope%20of%20is%20in.md) |
| [Named arguments and defaults](Check%20named%20arguments%20and%20defaults%20on%20direct%20calls.md) | [Direct calls](Decide%20the%20level%20for%20default%20arguments.md) |
| [BigInt](Implement%20arbitrary%20precision%20integers.md) and [Percentage](Implement%20percentages.md) | [Number types](Decide%20when%20to%20support%20BigInt%20and%20Percentage.md) |
| [Numeric members](Complete%20built-in%20numeric%20operations.md) | [Built-in members](../checker.md#526-built-in-members) |

## Integrated through a8acd0c91

| Slices | What runs on both engines | Design |
| --- | --- | --- |
| 1, 2, 3, 3b–3g | Sized integers, bounds, flow facts, assertions, contracts and saved tests | [Facts and contracts](../checker.md#6-facts-and-contracts) |
| 4, 5, 5b | Range loops, `do`, loop results and functions returning `Never` | [Loops](../checker.md#510-for-over-a-range) and [Never](../checker.md#513-never) |
| 6a, 6b, 6c1, 6c2, 7 | Float arithmetic, `Float32`, proven integer division, remainder and power | [Numbers](../checker.md#512-integer-division-remainder-and-power) |
| 8a–8d, 10c | Optionals, narrowing, contracts, `??` and `?.` | [Optionals](../checker.md#515-optionals) |
| 9a–9c, 10a–10b, 11a–11b | Structural objects, defaults, readonly fields, spreads, updates and tuples | [Objects](../checker.md#518-types-and-objects) and [tuples](../checker.md#519-tuples) |
| 12a–12c, 13a–13d, 14a–14b, 17a–17b | Patterns, exhaustive matches, literal types, unions, tagged alternatives and enumerations | [Patterns](../checker.md#517-when) and [unions](../checker.md#520-unions) |
| 15a, 15b1 | Failure handling in the IR, declared errors, `throw` and `try` in Fa | [Errors](../checker.md#525-errors) |
| 18a, 18b1 | Array literals, length, proven reads, equality and printing | [Arrays](../checker.md#524-arrays) |

## Closing the level

1. For each slice, start with a failing case and [review relevant legacy programs](../../conformance/README.md#admitting-a-legacy-program). Record decisions in the component design and keep later constructs behind `E-LEVEL-1`.
2. Run the [component checks](../compiler-architecture.md#tests-by-component) and `just test` on the integrated tree. Compare the interpreter with both JavaScript styles on Bun. Review any changes to expected output.
3. Link deferred scope to its destination, update [implementation notes](Revise%20the%20implementation%20notes%20of%20the%20documentation.md) and record the integrated result in the [journal](../journal.md). Open [level 2](Implement%20language%20level%202.md) once every level 1 test passes on every active engine.
