---
status: todo
priority: P2
milestone: alpha
area: Compiler
depends-on: ["[[Run the conformance programs of level 0 on every engine]]"]
tags: [compiler, levels]
---

# Implement language level 1

Numbers with ranges and floats, objects, types, unions, enumerations, `when`, optionals, errors, arrays, tuples, `for` and tests.

The level opens when every test of the previous one passes on every active engine. Admit the matching programs of `conformance/legacy/` as the [conformance guide](../../conformance/README.md#admitting-a-legacy-program) says.

## Slices

The level is too big for one step. Each slice below depends only on the ones before it, crosses every stage (checker, lowering, IR, interpreter, JavaScript) with its conformance programs, and is reviewed before the next one starts. What a slice does not bring yet stays refused with `E-LEVEL-1`. A slice gets its own task notes when it starts.

| # | Slice | New in the IR | State |
| --- | --- | --- | --- |
| 1 | Sized and ranged integers: `Int8` to `Int32`, `UInt8` to `UInt32`, `Integer<min, max>`, a value accepted where its range fits | Nothing: ranges exist | Landed and reviewed on 2026-12-20 |
| 2 | Flow facts: conditions, early exits, loops and mutation refine the range of a value. Two tasks: facts in branches, then facts in loops ([design](../checker.md#6-facts-and-contracts)) | Nothing: fewer checks | Landed on 2026-12-20 |
| 3 | `assert` | A stop that is not an overflow | Landed on 2026-12-20 |
| 3b | Relations between two values: `i < n`, exact offsets | Nothing | Landed on 2026-12-20: bounds between values, stored as stated ([section 6.9](../checker.md#69-storage-and-cost)) |
| 3c | Syntax of contracts: `where`, `ensures`, `predicate` in the parser and the formatter | Nothing | Landed on 2026-12-20 |
| 3d | `where` on the functions of a file, over integers and Booleans: learned by the body, proved at each call | Nothing: a clause is erased | Landed on 2026-12-20 |
| 3e | `ensures`: proved at each return, learned after a call | Nothing | Landed on 2026-12-20 |
| 3f | `predicate`: a Boolean function whose call gives its condition | Nothing: a function like another | Landed on 2026-12-20 |
| 3g | A `let` that saves a test (`let missing = isMissing(value)`): the place keeps the condition of its value | Nothing | Landed on 2026-12-20: the facts remember tests, which also keep an `or` and the negation of an `and` as written ([section 5.9](../checker.md#59-a-test-that-the-facts-remember)) |
| 4 | `for` over a range | Nothing: a `loop` | Landed on 2026-12-20 ([section 5.10](../checker.md#510-for-over-a-range)) |
| 5 | `do` blocks, `loop` as a value, `break` with a value | Nothing | Landed on 2026-12-20 ([section 5.11](../checker.md#511-do-blocks-and-loop-as-a-value)) |
| 5b | `Never`: as a written type, a call that never returns, a jump used as an operand (`1 + return`) | `Never` as a result type: a call of it ends its path | Landed on 2026-12-20 ([section 5.13](../checker.md#513-never)): `Never` as the result of a function, written or given by a body that is an expression, and its calls. A jump or a call used as an operand keeps `E-LEVEL-1` |
| 6a | `Float` in the IR and the engines | `Float64`, float constants, `divide` and `to_float` | Landed on 2026-12-20 |
| 6b | `Float` in the checker and the lowering: literals, `+ - * /`, comparisons, `Float(integer)`, printing | Nothing | Landed on 2026-12-20 ([section 5.14](../checker.md#514-floats)) |
| 6c1 | Float `//` `%%` `**` and their compound assignments | Nothing new: `floor_divide`, `floor_remainder` and `power` take two floats | Done on 2026-12-20 ([float arithmetic](../intermediate-representation.md#25-values), [section 5.14](../checker.md#514-floats)): the quotient comes from the remainder in both engines, the power is the platform's |
| 6c2 | `Float32` | `Float32` | Done on 2026-12-20 ([`Float32`](../intermediate-representation.md#float32), [section 5.14](../checker.md#514-floats)): an operation is the `Float64` one rounded where its destination is a `Float32`, and a `Float32` prints its shortest rounding that reads back |
| 6c3 | Constants and methods of floats: `Float.infinity`, `Float.nan`, `Float.maxValue`, `isNaN()`, `floor()` | Further float operations | |
| 7 | Integer `//`, `%%`, `**` with a proven divisor and exponent | Three operations with `or stop` | Landed on 2026-12-20 ([section 5.12](../checker.md#512-integer-division-remainder-and-power)) |
| 8a | Optionals in the IR and the engines | `None`, `T?`, the constant `none`, `equal` with `none` | Landed on 2026-12-20 ([section 2.3](../intermediate-representation.md#23-types)) |
| 8b | Optionals in the checker and the lowering, without narrowing: `T?`, `Optional<T>`, `none`, what goes where, the type of two branches, `==`, `is none`, printing | Nothing | Landed on 2026-12-20 ([section 5.15](../checker.md#515-optionals)) |
| 8c | Narrowing: a test, an assignment and an early exit say whether an optional holds a value; `??` | Nothing | Landed on 2026-12-20 ([section 5.16](../checker.md#516-narrowing-and-)): the presence of an optional is a value of the facts, and a read proved present has the inner type |
| 8d | Optionals in clauses: `where value is not none`, `ensures result is not none`, predicates | Nothing | Landed on 2026-12-20 ([section 5.16](../checker.md#516-narrowing-and-)): a clause or predicate tests the presence of a parameter or result |
| 9a | Records in the IR and the engines: the type, `record(…)`, a field read and assigned in place, value semantics | Records and places | Landed on 2026-12-20 ([records](../intermediate-representation.md#records)) |
| 9b | Records in the engines: equality and printing; JavaScript shares a record where no change can be seen | `equal`, `not_equal`, `to_text` and the console on records | Landed on 2026-12-20: [equality and printing](../intermediate-representation.md#record-equality-and-printing) in both engines, [record sharing](../javascript-output.md#record-sharing) in JavaScript |
| 9c | Objects in the checker and the lowering, including types, literals, fields, equality, printing and structural typing | Nothing | Complete on 2026-12-20. [9c3a](../intermediate-representation.md#structural-records) brought wider records to the IR and both engines. [9c3b](../checker.md#518-types-and-objects) landed the same rule in the checker and the lowering |
| 10a | Object field defaults and `readonly` | Nothing | Done on 2026-12-20 ([section 5.18](../checker.md#518-types-and-objects)). The checker supplies omitted values in field order and rejects writes through readonly fields. |
| 10b | Object spreads, `.=` | Nothing | Done on 2026-12-20 ([section 5.18](../checker.md#518-types-and-objects)): a spread is a part of the literal whose source is read once, an update a `do` block of unnamed locals and field assignments |
| 10c | Safe access `?.` on fields and tuple items | Nothing | Done on 2026-12-20 ([section 5.21](../checker.md#521-safe-access)): an `if` on `left == none` with `left` held once, the test of `??`; the lowering does not change |
| 11a | Tuples in the IR and the engines: the type, steps by position, value semantics, equality, printing, arrays in JavaScript | Nothing new: a tuple is a record whose fields are named by their positions | Landed on 2026-12-20 ([tuples](../intermediate-representation.md#tuples)): `(Int53, String)`, `pair[0]`, `(1, "one")` printed, `[1, "one"]` and `[...pair]` in JavaScript |
| 11b | Tuples in the checker and the lowering: `Tuple<…>`, `(a, b)`, `pair[0]` with a literal index, assignment of an item, equality, printing, destructuring if level 1 has it | Nothing | Landed on 2026-12-20 ([section 5.19](../checker.md#519-tuples)): a tuple type is an object type whose fields are named by their positions; destructuring stays at level 2 |
| 12a | `when` on integers, Booleans, floats and strings, with literal patterns, ranges and alternatives | Nothing beyond `if` chains | Landed on 2026-12-20 ([section 5.17](../checker.md#517-when)) |
| 12b | `when` on optionals and the `none` pattern | Nothing beyond `if` chains | Landed on 2026-12-20 ([section 5.17](../checker.md#517-when)) |
| 12c | `is` takes every pattern that `when` takes: literals, ranges, alternatives, `none` | Nothing beyond comparisons | Done on 2026-12-20 ([section 5.17](../checker.md#517-when)): one function builds the test of a pattern for a branch of `when` and for `is` |
| 13a | An optional is the union of `None` and its type, in the checker | Nothing | Done on 2026-12-20 ([section 5.20](../checker.md#520-unions)) |
| 13b | String literal types and their unions: `"north" \| "south"`, narrowing by `==` and `is`, `when` without `else` | Checker only, the IR keeps `String` | Done on 2026-12-20 ([section 5.20](../checker.md#520-unions)): a literal written as a type, its unions with literals and other kinds, narrowing by `==`, `!=`, `is`, `is not`, `when` without `else`, on both engines. The IR gets `String` and equality with the string |
| 13c | Unions by kind in the IR and the engines | `Type::Union` and `is`, including paths through unions | Implemented on 2026-12-20 in the [IR and interpreter](../intermediate-representation.md#unions) and [JavaScript](../javascript-output.md#unions). Checker and source lowering follow separately |
| 13d | Unions by kind in the checker: `String \| Integer`, a tuple, an object, `is Type` | The unions of 13c | Done on 2026-12-20 ([section 5.20](../checker.md#520-unions)). Written and inferred unions, narrowing and exhaustive matches run on both engines. |
| 14a | Named unions in the IR and the engines | Tagged alternatives, `tag` and data steps | Implemented on 2026-12-20 in the [IR and interpreter](../intermediate-representation.md#tagged-types) and [JavaScript](../javascript-output.md#tagged-types) |
| 14b | Named unions in the checker and the lowering | The tagged alternatives of 14a | Done on 2026-12-20 ([section 5.23](../checker.md#523-named-unions)). Construction, narrowing, patterns with `as` and stores run on both engines. |
| 15a | Errors in the IR and the engines: a function that `throws`, `throw`, `do … catch` | `throws` on a function, `throw`, `do … catch`: a failure ends a block as a `return` does, the handler is a block | Implemented on 2026-12-20 in the [IR and interpreter](../intermediate-representation.md#errors) and [JavaScript](../javascript-output.md#errors): one class of failures in JavaScript, an error that leaves the entry prints `error: ` and its text, status 1 |
| 15b1 | Errors in the checker and the lowering, first half: `Errors` types, `throws`, `throw`, `try` | Nothing: `try` is what the checker asks of a call that fails, the IR has no notion of it | Done on 2026-12-20 ([section 5.25](../checker.md#525-errors)): an `Errors` type is a named union of errors, the errors of a function are one union, declared exactly or inferred from one expression, and an error that leaves the top level ends the program on both engines |
| 15b2 | Errors in the checker and the lowering, second half: `catch` and `do … catch` | Nothing: the `do … catch` of 15a | |
| 15b3 | The `Error` type, `is Error` and the built-in error types (`IndexError`, `DivisionByZero`, …) | Nothing | |
| 16 | Errors, part 2: built-in errors, unproven `//` `%%` `**`, narrowing conversions | Operations that throw | |
| 17a | Enumerations in the IR and the engines | `Type::Enumeration` with integer values | Implemented on 2026-12-20 in the [IR and interpreter](../intermediate-representation.md#enumerations) and [JavaScript](../javascript-output.md#enumerations) |
| 17b | Enumerations in the checker and the lowering | Nothing | Implemented on 2026-12-20 in the [checker](../checker.md#522-enumerations) and [lowering](../lowering.md#3-expressions) |
| 18a | Arrays in the IR and the engines | `Array<T>`, `array`, `length`, proven index steps, equality and printing | Landed on 2026-12-20 in the [IR and interpreter](../intermediate-representation.md#arrays) and [JavaScript](../javascript-output.md#arrays) |
| 18b1 | Arrays in the checker and the lowering | Types, literals, lengths, proven reads, equality and printing | Implemented on 2026-12-20 in the [checker](../checker.md#524-arrays) and [lowering](../lowering.md#3-expressions) |
| 18b2 | Array access and update | Proven item assignment, negative indices and empty literals | Implemented on 2026-12-20 in the [checker](../checker.md#524-arrays) and [lowering](../lowering.md#3-expressions) |
| 18b3 | Array access after row 16 | `get` and an unproven index that throws `IndexError` on a read or assignment | |
| 19 | `for` over an array | Nothing: an index loop | |
| 20 | Arrays, part 2: `push`, `pop`, `insert`, slicing, `while let` | Built-in array operations | |
| 21 | `Range` values | Nothing: a built-in record | |
| 22 | Strings: index, slice, `length`, iteration | String operations | |
| 23 | `Fields` | Bit sets | |
| 24 | Inline arrays | Bounded arrays | |
| 25 | Wide integers: `Int64`, `UInt64`, `Int128`, `UInt128` | Wider ranges and computation | |
| 26 | Tests: `test` blocks and `fa test` | Test entries | |
| 27 | `BigInt` and `Percentage`, if they belong to this level | Big integers | |

Reasons of the order: the ranges and their facts come first because every later proof uses them (divisors, indices, narrowing). `//` with a proven divisor does not wait for errors. Optionals come before objects (an optional field defaults to `none`) and are the smallest union. `when` starts on simple values and each later type adds its patterns. Errors need records, tags and `when`. Unproven array reads need errors and `get` needs optionals.

## Questions to settle

The documentation leaves these open. Each one blocks the slice named, not the ones before.

| Question | Blocks |
| --- | --- |
| Is the loop variable of a range a ranged type or an `Integer` with a fact? [Decided](../checker.md#510-for-over-a-range) on 2026-12-20. An immutable `Integer` with bounds in the facts. | — |
| The text of the other stops of this level. [Decided for slice 4](../checker.md#510-for-over-a-range) on 2026-12-20. An open range uses the ordinary integer overflow stop. [Decided for slice 7](../checker.md#512-integer-division-remainder-and-power) on 2026-12-20. Division, remainder and power use the same stop. | — |
| Are the methods of built-in types (`push`, `toString()`, `isNaN()`, `wrappingAdd`) level 1, when methods are level 2? | 6c3, 16, 17b, 20, 22 |
| Where do `do`, `loop` as a value, `is in`, string operations, `BigInt` and `Percentage` belong? The level table does not name them. | 5, 22, 27 |
| How does an error that leaves the program print? [Decided](../intermediate-representation.md#34-failures) on 2026-12-20. `error: ` and the text `to_text` gives the error, then the status 1. | — |
| How do built-in errors print? [Named union members](../intermediate-representation.md#tagged-types) print their tag and data. [Enumeration members](../intermediate-representation.md#enumerations) print their names. | 16 |
| What does an array do before ownership exists (level 3): copy on every store, or refuse what level 3 will refuse? [Decided by Fable on 2026-12-20](../checker.md#524-arrays). Every store copies the value. Engines may share storage while no change is observable. Level 3 will ask for `copy` where a second owner appears. | — |
| Can an `Int64` above 2^53 pass as an `Integer` on JavaScript? | 25 |
| Do default arguments belong to level 1 or 2? Two design notes disagree. | — |
