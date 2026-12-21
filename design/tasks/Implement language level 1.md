---
status: done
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

**Completed on 21 December 2026** · [Verification at `c6ef092b6`](../journal.md#level-1-complete) · [Scope](../checker.md#scope-of-level-1)

Single-file programs run on the reference interpreter and on Bun with both JavaScript outputs. The [report example](../../conformance/level-1/field-facts/report.fa) combines a contract, a default argument, optional fields, array updates, UTF-8, large integers and a percentage.

```sh
cargo run -p fa -- compiler interpret conformance/level-1/field-facts/report.fa
cargo run -p fa -- run conformance/level-1/field-facts/report.fa
```

## Implementation by feature

The [checker design](../checker.md#5-level-1) covers the original work, including assertions, optionals, tuples and exhaustive matches. The notes below record individual integrations, their commits and the cases that exercise them.

| Area | Task records |
| --- | --- |
| Integers | [Types and bounds](Check%20and%20lower%20sized%20and%20ranged%20integers.md) · [JavaScript widths](Write%20integers%20narrower%20than%20Int53%20in%20JavaScript.md) · [64 and 128 bits](Support%20exact%2064-bit%20and%20128-bit%20integers.md) · [constant expressions](Use%20constant%20integer%20bounds%20and%20tuple%20positions.md) · [literal and disjoint ranges](Check%20integer%20literal%20types%20and%20disjoint%20ranges.md) |
| Arithmetic | [Constants and floats](Integrate%20numeric%20constants%20and%20float%20methods.md) · [conversions and failures](Handle%20failing%20integer%20operations%20and%20conversions.md) · [numeric operations](Complete%20built-in%20numeric%20operations.md) · [overflow policy](Distinguish%20release%20and%20development%20overflow%20checks.md) |
| Other numbers | [Scope](Decide%20when%20to%20support%20BigInt%20and%20Percentage.md) · [BigInt](Implement%20arbitrary%20precision%20integers.md) · [Percentage](Implement%20percentages.md) |
| Objects and matches | [Object alternatives](Distinguish%20anonymous%20object%20alternatives.md) · [literal members and bindings](Check%20literal%20members%20and%20pattern%20bindings.md) · [field proofs](Narrow%20local%20field%20paths.md) · [enumerations](Enumerate%20and%20parse%20enumeration%20members.md) · [flag sets](Implement%20Fields%20and%20flag%20membership.md) |
| Calls and control flow | [Argument rules](Decide%20the%20level%20for%20default%20arguments.md) · [named arguments and defaults](Check%20named%20arguments%20and%20defaults%20on%20direct%20calls.md) · [contracts](Reconcile%20the%20contracts%20documentation%20with%20the%20checker.md) · [jumps and Never](Resolve%20jumps%20and%20Never%20calls%20in%20operands.md) · [while let](Loop%20over%20optional%20values%20with%20while%20let.md) |
| Errors | [Handlers](Integrate%20catch%20handlers.md) · [Error and its payloads](Define%20Error%20and%20the%20built-in%20error%20types.md) |
| Iteration and membership | [Ranges](Support%20Range%20values.md) · [array loops](Iterate%20over%20arrays%20with%20for.md) · [membership rules](Decide%20the%20scope%20of%20is%20in.md) · [array membership](Check%20membership%20in%20arrays.md) |
| Array access | [Writes](Integrate%20array%20writes.md) · [bounds and get](Handle%20unproven%20array%20indices%20and%20get.md) · [slices](Check%20and%20lower%20array%20slices.md) · [inline storage](Implement%20inline%20arrays.md) · [growing arrays](Implement%20growing%20arrays.md) |
| Collection operations | [IR and engines](Integrate%20array%20operations%20in%20the%20IR%20and%20engines.md) · [methods](Check%20and%20lower%20array%20methods.md) · [construction and search](Construct%20and%20search%20arrays%20and%20strings.md) · [ordering and sums](Order%20and%20sum%20arrays%20without%20callbacks.md) |
| Text and bytes | [UTF-16](Integrate%20UTF-16%20strings%20in%20the%20IR%20and%20engines.md) · [indexing and iteration](Check%20string%20indexing%20and%20iteration.md) · [slices](Support%20string%20slices.md) · [transformations](Transform%20UTF-16%20strings.md) · [Bytes and UTF-8](Implement%20Bytes%20and%20UTF-8%20conversion.md) |
| Tools and records | [Standalone tests](Run%20test%20blocks%20with%20fa%20test.md) · [implementation notes](Review%20the%20level%201%20implementation%20notes.md) |

## Verification

- [Fa programs](../../conformance/level-1/) cover diagnostic locations, standard output, standard error and exit status. [IR programs](../../conformance/ir/level-1/) exercise the engines independently.
- Run the [component checks](../compiler-architecture.md#tests-by-component) and `just test` from the root. Use `just tasks list --tag level-1 --status done` for the complete task history.
- [Level 2](Implement%20language%20level%202.md) adds multi-file programs and function values. [Level 3](Implement%20language%20level%203.md) adds references and effects. [Level 4](Implement%20language%20level%204.md) adds native execution.
