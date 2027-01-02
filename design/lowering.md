# Lowering

The lowering turns a [checked program](checker.md) into the [intermediate representation](intermediate-representation.md) (IR). It decides the order of evaluation, every temporary, every conversion and every runtime check. It decides nothing about the validity of the program: the checker did, and its answers are in the tree.

The crate is `fa-lowering` (`packages/lowering`). It reads the checked program and never the syntax tree. Its result always passes the validator of the IR: a failure there is a bug of the lowering.

## 1. Principles

1. **The order of the source is the order of the statements.** Operands are evaluated from left to right, each one once.
2. **A constant and a local are used where they are.** An operation or a call can need a temporary, as can an enumeration constant printed directly. To keep the order of the source, a local that a later operand of the same expression assigns is copied to a temporary when it is read.
3. **The last operation writes to the value the source names.** In `let total = a + b`, the addition goes to `total`, not to a temporary copied into it.
4. **No optimization.** `1 + 2` is an `add`. The lowering never folds, never removes and never reorders.

**After an edit.** [`lower_after`](../packages/lowering/src/lib.rs) can receive the last program. A function whose body was [not checked again](incremental-compilation.md#what-a-session-keeps) comes from it, with its ownership decided. The [assembly](../packages/lowering/src/assembly.rs) finds what it names by identity, and shares the function with the last program when every position is the same. [The parts of a clean build](incremental-compilation.md#a-clean-build-in-parts) go through the same assembly: each one is lowered alone, and the whole program takes every function from them.

## 2. Names and types

| Source | IR |
| --- | --- |
| A function, method or specialization | A function. [The assembly](../packages/lowering/src/assembly.rs) keeps the declared functions in the order of the source, then those that they, the tests and the entry need in the order of their first use. It numbers repeated names, as in `value.1`. |
| A [test declaration](../packages/lowering/tests/programs/tests.test.ir) | A parameterless function `%test0`, `%test1`, … in source order. The IR also records its mode, qualified name and declaration location. |
| The top-level statements and any source entry call | The function `%entry`, last, with the result of its checked block |
| A [module binding](../packages/lowering/tests/programs/module_values.ir) | A local that the entry declares, then exposes. A function using it shares its storage with `mut count = module 0`. |
| A function parameter or local of type `(Integer) => String` | `Function<(Int53): String>` for JavaScript, with `throws` when the checked type has errors |
| `Set<T>`, `Map<K, V>` and their growing forms | `Set<T>` with item type `T` or `Map<K, V>` with item type `(K, V)` |
| A parameter, a `let`, a `mutable` | A local of the same name and of the type of its declaration. When the function already has a local of this name, the next ones are `name.1`, `name.2`, … in the order of their declaration. |
| An intermediate result | A temporary `%0`, `%1`, … of the type of its expression, numbered in the order of creation in the function, declared in the block that computes it |
| A loop | A label `@0`, `@1`, … numbered in the order of the source in the function |
| `Integer` | `Int53` for JavaScript, `NativeInteger` for native code |
| `Float`, `Float64` | `Float64` on both targets |
| `Float32` | `Float32` on both targets |
| `Percentage` | `Percentage` on both targets |
| `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32` | The range of the same name |
| `Int64`, `UInt64`, `Int128`, `UInt128` | The wide range of the same name, or `WideInteger<a, b>` for a refinement |
| `BigInt` | `BigInt` on both targets. A literal keeps its `n` suffix. |
| `Integer where self is in a..=b`, `Int8 where …`, … | `Integer<a, b>`; an end that the condition leaves open is the end of the base type, so `Integer where self >= 0` is `Integer<0, 9007199254740991>` for JavaScript. Several ranges, like `Integer where self != 0`, are the one range that holds them. |
| `Boolean`, `String`, no result, `Never` | `Boolean`, `String`, `Void`, `Never` |
| `String \| Integer` and other unions | `fa_ir::Type::union` orders the alternatives by kind. For example, `Int53 \| String` on JavaScript. |
| `"north"`, `"north" \| "south"`, `"auto" \| Integer` | `String`, `String`, `Int53 \| String`: a literal type is `String`, and the literals of a union are its one `String` alternative. |
| `T?`, `Optional<T>`, `None` | `T?` with the IR type of `T`, read from the store of the checked program, and `None`: `Int8?`, `Int53?`, `Float64?` |
| `type Color = Enum { red, green, blue }` | `Enum { red, green, blue }` with the names and integer values in declaration order. |
| `Array<T>`, `GrowingArray<T>`, `InlineArray<T, …>` | The array of the same name, containing the initialized items. |
| `Byte`, `Bytes` | `UInt8`, `Bytes` |
| Named union members | A tag for each member. A literal member uses a transparent tag unless it is an error. |
| Multiple object alternatives | One transparent tag per alternative, with the corresponding record as its data. |
| An object type, and a name given by `type` | The record of its fields, in their order, read from the store: `{ x: Int53, y: Int53 }`. A name is the type it names. A tuple type is an object type whose fields are named by their positions, so the same code writes the tuple of the IR: `Tuple<Integer, String>` is `(Int53, String)`. |

**Modules and entries.** The checker resolves imports and aliases and supplies the initialization order. Each [entry](../conformance/level-2/modules/entry.fa) calls its initializers in order and emits `expose count as module 0` immediately after declaring the local. A [top-level value](../conformance/level-3/references/module-statements.fa) without an initializer is exposed after its own statement. Other functions share the storage of their module values from their first statement, so that a read sees the last assignment and copies nothing. Each test has its own initialization.

The checked top-level statements precede a source entry call. The operation `arguments()` supplies an `Array<String>` when needed. The generated `%entry` itself takes no parameters and returns `Void` or the integer status.

**Source locations.** The source map resolves a checked function's declaration span to its file. The lowering resolves the start of each check, assertion and test span to a file-relative line and character column, both counted from one. A [parameter default](../conformance/modules/level-2/parameter-location/example.fa) checked as a helper uses its declaration file for that function. A [field default](../conformance/modules/level-2/field-location/Box.fa) expands in the body that constructs the object. When the span belongs to another file, the location names that file explicitly, as in `at "Box.fa" 4:19`. [Nested defaults](../conformance/modules/level-2/nested-field-location/main.fa) follow the same rule for each operation.

**Specialization.** Only concrete types and implementations reach lowering. A [generic callback parameter](../conformance/level-2/generics/callbacks.fa) used at several types becomes a record of closures. Each call reads the field for its signature. Checking an [unused generic body](../packages/lowering/tests/programs/unused_generic_callback.ir) contributes no runtime function.

An ordinary local enters the IR when its declaration is lowered. A declaration that the checker removed because it can never run gives none.

The type of a declared local can differ from the range of its value: `let wide: Int16 = a`, with `a: Int8`, copies `a` into an `Int16`, and `let small: Integer where self is in 0..=10 = five` copies an `Integer` that the checker knows to be 5. The IR accepts both: a narrower type holds the [proof of the checker](intermediate-representation.md#23-types), which the interpreter verifies. The type of an arithmetic expression is the type the checker checked its result against, so its temporary or the local that receives it has that range, and an intermediate result keeps its checked integer representation.

## 3. Expressions

Each expression becomes statements, then an operand that holds its value.

| Expression | Statements | Operand |
| --- | --- | --- |
| A scalar literal | None | The constant |
| `[a, b]` | Each item in order, then `local %0: Array<T> = array(a, b)` | `%0` |
| `items.length` | `local %0: Int53 = length(items)` on JavaScript | `%0` |
| `items[index]` with a local or constant index | None for a plain local array | The place `items[index]` |
| A value | None | The local |
| `-a` | `local %0: Int53 = negate(a)` | `%0` |
| `a + b`, `a - b`, `a * b` | `local %0: Int53 = add(a, b)` | `%0` |
| [`small.bitNot()`](../packages/lowering/tests/programs/bits.ir) on a `UInt8` | `local %0: UInt8 = bit_not(small)` even when stored into a wider integer | `%0` |
| `one.shiftLeft(32)` on an `Integer` on JavaScript | `local %0: Int53 = shift_left(one, 32) or stop "Integer" at 6:14` even with overflow checks disabled | `%0` |
| `Integer(color)` | `local %0: Int53 = color` | `%0` |
| [`Int8.parse(text)`](../packages/lowering/tests/programs/parse_numbers.ir) | `parse_integer(text)` into a `BigInt?`, failure on `none`, then two range comparisons and `to_integer` | An `Int8` or a thrown `ParseError` |
| [`Float32.parse(text)`](../packages/lowering/tests/programs/parse_numbers.ir) | `parse_float(text)` into a `Float64?`, failure on `none`, then `to_float` | A `Float32` or a thrown `ParseError` |
| [`UInt64.truncate(value)`](../packages/lowering/tests/programs/float_integer.ir) | The rounded float and its range test, then `local %10: UInt64 = to_integer(%3)` | `%10` |
| `BigInt(a)` on a bounded integer | `local %0: BigInt = to_bigint(a)` | `%0` |
| [`UInt8(value)`](../packages/lowering/tests/programs/arbitrary_integers.ir) on a big integer | The range guard when needed, then `local %6: UInt8 = to_integer(%1)` | `%6` |
| [`(a)%` or `Percentage(a)`](../packages/lowering/tests/programs/percentages.ir) | `local %0: Percentage = to_percentage(a)` | `%0` |
| `Float(a)` on an integer or a percentage | `local %0: Float64 = to_float(a)` | `%0` |
| `Float32(a)` on an integer or a `Float` | `local %0: Float32 = to_float(a)` | `%0` |
| `a / b` on floats | `local %0: Float64 = divide(a, b)` | `%0` |
| `ratio.round()`, `single.sqrt()`, `ratio.isNaN()` | `local %0: Float64 = round(ratio)`, `local %0: Float32 = square_root(single)`, `local %0: Boolean = is_nan(ratio)` | `%0` |
| `Float.maxValue`, `Int8.minValue` | None | The constant `1.7976931348623157e308`, `-128` |
| `a // b` | `local %0: Int53 = floor_divide(a, b)` | `%0` |
| `a %% b` | `local %0: Int53 = floor_remainder(a, b)` | `%0` |
| `a ** b` | `local %0: Int53 = power(a, b)` | `%0` |
| `a + b` on strings | `local %0: String = concatenate(a, b)` | `%0` |
| `a == b`, `a < b` | `local %0: Boolean = equal(a, b)` | `%0` |
| `not a` | `local %0: Boolean = not(a)` | `%0` |
| A reference to `f` | `local op: Function<(Int53): Int53> = closure f()` for an integer identity function | `op` |
| A lambda capturing `n` | The operands of its captures in order, then `closure %lambda(n)` | The closure local |
| A [call through a function value](../packages/lowering/tests/programs/function_values.ir) | The callee in a local, the arguments in order, then `local %1: Int53 = call @%0(2)` for an integer result | `%1` |
| `f(a, b)` with a result | `local %0: T = call f(a, b)` | `%0` |
| `f(a, b)` without result, or of type `Never` | `call f(a, b)` | None |
| `{ y = b, x = a }` | Each value in the written order, then `local %0: { x: Int53, y: Int53 } = record(a, b)` in the order of the type | `%0` |
| `line.start.x` on a local | None | The place `line.start.x` |
| `f().x` | `local %0: { x: Int53 } = call f()` | The place `%0.x` |
| `{ ...point, x = a }` | `local %0: { x: Int53, y: Int53 } = record(a, point.y)` | `%0` |
| `{ ...f(), x = a }` | `local %0: { x: Int53, y: Int53 } = call f()`, then the record of `a` and `%0.y` | The record |
| `throw error` | The statements of `error`, then `throw %0` | None |
| `try f(a)` | Those of `f(a)`: `try` leaves no trace | That of `f(a)` |
| `load() catch error => 0` | `local %0: Int53` then `do { %0 = call load() } catch error: Failure.Bad { %0 = 0 }` | `%0` |

**[Closures](../conformance/level-2/closures.fa).** The implementation receives its captured locals first, followed by its visible parameters. A stored closure binds a snapshot of each capture at creation. For an indirect call, lowering saves the callee before the arguments, including when a field or indexed item supplied it.

A [directly used local function](../conformance/level-2/local-functions.fa) can instead read the current locals. No value stands for it: a call lends it the places that it captures, before the written arguments, as in `call %add(borrow(count), 3)`. It lends a `state` number too, even to a function that only reads it: an observer that makes the call then follows the number [when the function reads it](../conformance/level-6/functions/captured-functions.fa), and not at each call. The checker selects which [callback uses](../conformance/level-2/borrowed-callbacks.fa) can keep these live reads. The builder then writes the closure where the call uses it, and does the same for an adapter or a [generic callback](../conformance/level-3/references/generic-callback-captures.fa).

A function that [uses another local function](../packages/lowering/tests/programs/nested_functions.ir) does not capture it. It receives the places that this one needs, once each, and [builds it again](../packages/lowering/src/closures.rs) where it uses it. A closure given instead would be an opaque value: nothing would see that it [changes a list that a task reads](../conformance/level-5/loans/captured-functions-errors.fa). A function is therefore lowered after the code that creates it, which knows what to give.

Two of these functions can use [other names for one place](../conformance/level-6/functions/two-names.fa), after `use names = box.names`. The function that calls both then receives the place under each name. When it can change one of them, the builder also gives it the owner of the place, here `box`, and marks the other parameters [`shared`](intermediate-representation.md#22-function).

**Dispatch.** A method call supplies the receiver before the written arguments. A method reference through the type takes the instance as its first parameter. A [common method on a union](../conformance/level-2/methods/common.fa) uses ordinary tests and branches. The receiver and supplied arguments are evaluated once, then the selected implementation supplies its own omitted defaults. Method names need no runtime lookup.

**Generated functions.** [Partial application](../conformance/level-2/partial-application.fa) captures bound values when the expression runs. A [composition](../conformance/level-2/composition.fa) calls its steps in order. The checker also supplies [adapters](../conformance/level-2/function-adapters.fa) when an argument or result needs a different representation. All three use ordinary closures and calls. The checker proves the contracts before lowering.

A call of a function returning `Never` lowers to a statement with nothing following it in its block ([example](../packages/lowering/tests/programs/never_call.ir)). A branch of an `if` that ends with it assigns nothing ([example](../packages/lowering/tests/programs/never_branch.ir)). A [`throw`](../packages/lowering/tests/programs/throw.ir) ends its path the same way.

For [an operand that leaves](checker.md#513-never), the checker supplies the prefix of operations that still run as a `do` block. Short circuits retain the other path. The absent arm of `value ?? return 4` evaluates its right side as a statement, and the present arm alone writes the result. See the [source](../packages/lowering/tests/programs/never_operands.fa) and [IR](../packages/lowering/tests/programs/never_operands.ir) for the order of calls, the fallback and a Boolean expression that returns early.

The errors of a function, and those that leave the top level, are the error type of its IR function, `throws` and the lowering of their union; a function that cannot fail writes none. A call carries no mark: the callee says whether it can fail ([a function that propagates with `try`](../packages/lowering/tests/programs/propagate.ir), [a top level that fails](../packages/lowering/tests/programs/top_level_failure.ir)).

**[`catch`](checker.md#525-errors). Decided by Fable on 2026-12-20.** The two blocks use the same lowering as the branches of an `if`. For [a value](../packages/lowering/tests/programs/catch_value.ir), each completing block assigns the result local. For [a statement](../packages/lowering/tests/programs/catch_statement.ir), neither needs a destination. The error local enters the IR after the first block and before the handler, with the type the checker gave it. A [partial handler](../packages/lowering/tests/programs/catch_partial.ir) tests the tag and throws the remaining error from the handler. A `do` on the left writes its statements in place as usual.

With overflow checks enabled, an arithmetic operation that the checker marks as possibly overflowing ends with `or stop "Name" at line:column`. The name is the type of the expression as the documentation writes it (`Integer`, `Int8`, `Integer where self is in 0..=200`). The place is the first character of the expression, both numbers counted from 1.

An [uncertain divisor, exponent or integer conversion](../packages/lowering/tests/programs/guarded_arithmetic.ir) arrives as an ordinary conditional with a throwing branch. The operation reads the successful result only. Both operand order and handler scope follow the usual expression walk.

[Explicit methods](../packages/lowering/tests/programs/integer_policies.ir) select `or wrap`, `or saturate` or `or none` directly. The optional result of a checked method lowers like `??` with an `ArithmeticError` thrown on the absent path. A wider store first takes a temporary with the receiver's bounds. Plain JavaScript `Integer` wrapping and saturation use an `Int64` temporary, then `add(result, 0) or stop` checks the safe bound even in release.

With checks disabled, a possible overflow becomes `or wrap` on native targets, fixed-width integers and refined intervals. A plain JavaScript `Integer` uses `or round`. A possible overflow carries the whole destination interval as its fact, so the same proof applies to a wrapped result. A rounded value requires [additional care](intermediate-representation.md#25-values) before relying on its bounds. A compiler-generated counter with a potentially open end keeps its stop in both modes. A wrap or stalled increment could break the strict progress required by a range loop.

The [proof of the divisor or exponent](checker.md#512-integer-division-remainder-and-power) leaves no test in the IR. The [average of two bytes](../packages/lowering/tests/programs/floor_divide.ir) and a [decimal digit](../packages/lowering/tests/programs/floor_remainder.ir) fit their destinations. The [square of a byte](../packages/lowering/tests/programs/power.ir) can overflow and carries `or stop`. The checker has already turned each compound assignment into an assignment of the same operation.

**[Named unions](checker.md#523-named-unions). Decided by Fable on 2026-12-20.** Each member gives the IR a [tagged type](intermediate-representation.md#tagged-types) with its qualified name and optional data type. The [three constructors](../packages/lowering/tests/programs/named_union.ir) write `tag(Shape.Point)`, `tag(Shape.Labelled, "north")` or `tag(Shape.Circle, %0)` after building the data. A member pattern uses the ordinary `is` even for a member without data. Its tag distinguishes it directly. A named literal member uses a transparent tag to print the data alone. A literal member of `Errors` keeps an ordinary tag for its qualified name. Anonymous string literals share the IR type `String` and need equality with their text. The last exhaustive branch needs no test. A narrowed member keeps its place like a record. The first field of a tagged alternative is its data. The same path selection gives `shape[Shape.Circle]` for an object argument and `shape[Shape.Circle].radius` for a read or assignment, including through a spread.

**[Member bindings](../packages/lowering/tests/programs/member_bindings.ir).** A checked local names a place. A branch binding names the subject for object data and the data step for other data. The ordinary check for writes in a block decides whether the branch can change the subject. If so, a local saves the initial value at branch entry. Otherwise the reads use the place directly when its type suffices. A narrowed scalar binding on a wider union gets its own local, so operations on it receive the narrowed IR type. The exhaustive three-way match needs two tests and reads `shape[Shape.Circle].radius` or `shape[Shape.Labelled]` in place.

**[Named and omitted arguments](checker.md#528-named-arguments-and-parameter-defaults).** The checker supplies the bindings in evaluation order. The lowering saves the [written arguments](../packages/lowering/tests/programs/argument_order.ir) first, then calls [default helpers](../packages/lowering/tests/programs/default_arguments.ir) using earlier parameters. A [default that waits for one inside a pattern](../packages/lowering/tests/programs/argument_defaults.ir) runs inside a generated entry to the function. An optional record distinguishes an omitted argument from an explicitly supplied `none`. A [variadic call](../conformance/level-2/variadic.fa) assembles the trailing values and spreads into one array.

**[Fields](checker.md#527-fields).** A [mask](../packages/lowering/tests/programs/flags.ir) enters a typed place even as an operand. This gives every engine the paths and width needed to print, compare and combine flags. Union, difference and subset preserve the left operand across any writes in the right one. `is not in` negates the subset test. `flag_names` produces the array of paths and `flag_bits` converts the set to an integer.

**[Enumerations](checker.md#522-enumerations). Decided by Fable on 2026-12-20.** The [member](../packages/lowering/tests/programs/enumeration.ir) is an integer constant. A comparison, argument, field or return can use it directly. The console and `to_text` need the member name, so a constant printed directly first goes into a local of its enumeration type. [Conversion to an integer](../packages/lowering/tests/programs/pinned_members.ir) writes the operand to an integer place, using the destination when there is one. The checker has proved that the value fits.

**[Floats](checker.md#514-floats).** A literal that adapted to a float is already a float constant. Its bits preserve `-0.0`. The [arithmetic and template](../packages/lowering/tests/programs/floats.ir), [floor division, remainder and power](../packages/lowering/tests/programs/float_floor_division_and_power.ir) included, use the same operations as for integers, with `Float64` locals and no `or stop`. A [comparison chain](../packages/lowering/tests/programs/float_chain.ir) uses the same conditional blocks. The checked operands of [integer division](../packages/lowering/tests/programs/divide.ir) each carry the conversion of `Float(integer)`, so each becomes a `to_float` in source order before the `divide`. A conversion of a float to itself leaves no operation.

**[`Float32`](../packages/lowering/tests/programs/float32.ir).** A literal that adapted to a `Float32` is already its binary32 value, which the constant writes with every digit (`0.10000000149011612`). An operation keeps the operands the checker gave it, `multiply(single, 2.0)`, and a conversion each way is a `to_float` whose destination gives the type. A float operation stores into a local of its own float type: the IR [rounds where the destination says](intermediate-representation.md#float32), so `let product: Float = single * 0.1` is `local %0: Float32 = multiply(single, 0.10000000149011612)` then `local product: Float64 = %0`, as integer arithmetic takes a temporary before a union. Decided by Fable on 2026-12-20.

**[Extrema](../packages/lowering/tests/programs/extrema.ir).** An integer selection holds both operands and uses their comparison. The float and percentage operations use `minimum` and `maximum`, since comparing with `<` alone would give a different answer for NaN and signed zero.

**[Members of the number types](checker.md#526-built-in-members).** Decided by Fable on 2026-12-20. A method of a float becomes its [function of one float](intermediate-representation.md#25-values), on its receiver evaluated once: `(left / right).isNaN()` is `local %0: Float64 = divide(left, right)` then `local %1: Boolean = is_nan(%0)`, and `ratio.round()` on a `Float32` is `local %0: Float32 = round(ratio)`. A constant is the constant it stands for, so `Float.maxValue * 2.0` is `multiply(1.7976931348623157e308, 2.0)`. A `Float32` constant that is printed goes into a local of its type first, as a member of an enumeration does, since its type chooses its printed form. One arm of `Builder::expression` lowers every expression of one operand (`ToFloat`, `Not`, `Length` and the methods of a float) through `unary_operator`: the function is on the recursive path, and one more arm overflowed the stack of the deepest accepted code. See [the example](../packages/lowering/tests/programs/float_members.ir).

**[Unions by kind](checker.md#520-unions). Decided by Fable on 2026-12-20.** An alternative goes straight into a [store, argument or result](../packages/lowering/tests/programs/union_values.ir). Integer arithmetic first writes an integer destination for its range check. A [kind test](../packages/lowering/tests/programs/union_tests.ir) uses the exact alternative of the local, so `value is Integer` on `Int8 | String` lowers to `is(value, Int8)`. Testing `None` stays `equal(value, none)`. Several alternatives use the ordinary `or`. A [`when` value](../packages/lowering/tests/programs/union_branches.ir) uses the same conditional blocks as an `if`, with the last exhaustive branch as the final `else`.

**[Numeric alternatives](../packages/lowering/tests/programs/integer_representations.ir).** The lowering keeps the ordinary and wide representations separate, even when their bounds coincide on the [native target](../packages/lowering/tests/programs/integer_representations.native.ir). Within each kind, [disjoint intervals](../packages/lowering/tests/programs/integer_unions.ir) share one range spanning the alternatives. The checker supplies the comparisons that select an interval. A typed temporary keeps the intended representation of a constant when a bare constant could select a different alternative.

**[Object alternatives](../packages/lowering/tests/programs/record_choice.ir).** A checked `ObjectAlternative` constructs a transparent tag, `Fa.Object` with the key of the object type. Two types that only differ by `state`, `readonly` or a default share this key. The chosen object remains identifiable when two literal fields both lower to `String`. A narrowed path selects the data by tag. A [shared field](../conformance/ir/level-1/shared-fields.ir) selects a named field on any of the listed record payloads. A checked conditional handles alternatives whose field types require separate conversions. The checker also supplies any reconstruction needed on a [store into a larger union](../packages/checker/src/record_stores.rs).

**[String literal types](checker.md#520-unions). Decided by Fable on 2026-12-20.** A literal alternative is tested by `equal` with its string, never `is`: a [`when` over a `Direction`](../packages/lowering/tests/programs/literal_when.ir) is a chain of `equal(direction, "north")`, and over [`"auto" | Integer` or `"low" | "high" | None`](../packages/lowering/tests/programs/literal_unions.ir) the IR compares the union with the string. The lowering compares the IR types where it compared the checked types: a read narrowed from `Direction` to `"north"` is a `String` read as a `String`, with no store, and a template takes a part of a literal type as a string, with no `to_text`.

A [narrowed field](../packages/lowering/tests/programs/optional_field.ir) follows the same rule as a narrowed local. A scalar operand goes through a local of its type. A method that changes a collection or a loop that binds an item needs the original storage. `Builder::project` follows the path with the indices already held by the checker, including across a narrowed optional array. A narrowed object, tuple or tagged member stays in place. Each checked assignment step keeps the record type and field position, so reads and writes both use the [IR record offset](intermediate-representation.md#24-operands-and-constants). Tuple items precede object fields when both are possible. A constructor with two possible record layouts first writes its own local.

**Equality of narrowed records.** Two places can have additional shared kinds with incompatible types. For example, after narrowing `Point | Integer` and `Point | Float` to `Point`, comparing the original places would require the IR to compare integers with floats. In this case a store makes one narrowing explicit before equality.

**[Optionals](checker.md#515-optionals).** `none` is the constant `none`. A `T` or a `none` that goes where a `T?` is expected is a plain store, as an integer that goes into a narrower range: `local latest: Int53? = 3`, then `latest = none`, with no operation that wraps it ([example](../packages/lowering/tests/programs/optional_parameters.ir)). `==`, `!=`, `is none` and `is not none` are `equal` and `not_equal` on the optional and its other operand ([example](../packages/lowering/tests/programs/optional_equality.ir)). A template gives a part that is an optional to `to_text`, a `String?` included, and the console calls take it as it is. The local of an `if` or a `loop` value whose ways give a value and `none` has the optional type ([example](../packages/lowering/tests/programs/optional_join.ir)). An `is not none` that is always true is a `do` block: the value it tests is evaluated, which writes nothing for a local, then `true`. Integer arithmetic checks its result against an integer local, so one whose destination is an optional (`if ready { key * 2 } else { none }`) goes to a temporary of its own type first.

**[Objects](checker.md#518-types-and-objects).** A literal evaluates its values in the written order, each an operand like an argument of a call (a later value that assigns a local read earlier copies it first), then builds the record with the operands in the order of the fields: a nested literal is a temporary of its own, as `record` asks. After the written values, the checker supplies [defaults](../packages/lowering/tests/programs/object_defaults.ir) in field order as ordinary operands. An omitted optional field without a default contributes the constant `none`. Defaults and `readonly` leave the record type unchanged. A field read is a place: the place of its local with one more position, read where an operand is read, so a field of a local that a later operand assigns is copied to a temporary first, as the local would be. A field of any other expression reads that expression into a temporary first. An assignment of a field assigns the place, `line.start.x = 3`, and a compound one reads it in the operation: `line.start.x = add(line.start.x, 1)` ([example](../packages/lowering/tests/programs/objects.ir), [order](../packages/lowering/tests/programs/object_order.ir), [a copy](../packages/lowering/tests/programs/object_copy.ir), [arguments and results](../packages/lowering/tests/programs/object_calls.ir)). An equality of objects and a printed object take the path of any other value: `equal(line, other)`, `to_text(line)` in a template and the object itself as an argument of the console ([equality](../packages/lowering/tests/programs/object_equality.ir), [printing](../packages/lowering/tests/programs/object_printed.ir)). A [tuple](checker.md#519-tuples) is an object in the checked program, so it takes all of these paths with no line of its own: `(a, b)` is `record(a, b)` and `pair[0]` the place `pair[0]` ([example](../packages/lowering/tests/programs/tuples.ir), [nested and optional](../packages/lowering/tests/programs/tuple_nested.ir)).

**Configuration records.** For a typed configuration object, lowering pairs each operand with its [field origin](intermediate-representation.md#records) before ordering the fields. A checker-supplied configuration default gets `default(…)`. A field from a configuration spread gets `spread(…)`. An explicit field retains the ordinary operand, even when the expression reads a default from another object.

**[Arrays](checker.md#524-arrays). Decided by Fable on 2026-12-20.** An [array literal](../packages/lowering/tests/programs/array_literals.ir) uses the operand walk of a call. A nested array or record gets its own local. A length reads a plain array, so a narrowed union first goes through a store. A [checked index](../packages/lowering/tests/programs/guarded_index.ir) can bind the length of the saved receiver before running the index expression. Each bounds check and the original index in the error refer to that one access. A proven index adds `PathStep::Index` with a constant or local. An index that is itself a path goes into a temporary. The [evaluation order](../packages/lowering/tests/programs/array_order.ir) preserves the array if the index expression writes it and preserves the item if a later operand writes the array or its index. The [sum](../packages/lowering/tests/programs/array_sum.ir) reads the length once and uses `items[index]` directly. Only the integer addition needs an overflow check.

**Item assignment and negative indices. Decided by Fable on 2026-12-20.** The checked path selects fields and indices with the same steps as a read. The [doubling loop](../packages/lowering/tests/programs/array_double.ir) writes directly to `items[index]`. Only the multiplication can overflow. The checker holds a computed index before the value, so [a field assignment and an update](../packages/lowering/tests/programs/array_field.ir) each call the index function once. The [last item](../packages/lowering/tests/programs/array_last.ir) uses ordinary `length` and `add` followed by a proven index. No bounds test or sign test remains.

**[Inline arrays](../packages/lowering/tests/programs/inline_array.ir).** The IR array holds the initialized items and names the capacity, which only the native target uses. The checked program supplies each dynamic capacity test, the failure before publication and the constant obtained after evaluating a capacity receiver.

**Growing arrays** use the operations of dynamic arrays. `Array.from` and `GrowingArray.from` store the items [in the other storage](intermediate-representation.md#23-types). The checker has already ruled out changes that would move or remove an item.

**[Bytes](../packages/lowering/tests/programs/bytes.ir).** `filled_bytes`, `to_bytes` and `bytes_to_array` give the result its own type. Length, slicing, iteration and checked item operations use the ordinary bounds. A path through a union can [select bytes explicitly](../packages/ir/tests/programs/bytes.ir) when an array or tuple is also present.

**[Array methods](../packages/lowering/tests/programs/array_methods.ir).** A mutating call keeps its receiver as a place. The checked program expresses `clear` as the store of an empty collection, which also fills a place whose value moved away, and `reserve` as evaluation of its argument. In a union, the store in a lent place [selects the collection](../conformance/level-3/effects/variadic-clear.fa) that this place holds. Both preserve evaluation of the receiver's indices. There is no storage hint in the IR.

**[Sets and maps](../packages/lowering/tests/programs/map_key.ir).** A literal lowers to `array` with the destination table type. A map entry first becomes a tuple. The order of `key_index(table, key)` operands is fixed in the IR. The source `key in table` evaluates the key first, while `table[key]` evaluates the table first. The builder saves an earlier operand when the later one might change it. A negative position means absence. The checked branch supplies `none` or throws `KeyNotFound` as required. A proven lookup can read `table[position][1]` directly.

[Updates](../conformance/level-2/tables/mutation.fa) use `table.put`, `table.take` and ordinary writes through the value slot. A [narrowed collection](../conformance/level-2/tables/unions.fa) in a union keeps its original place with an explicit `[as:array]`, `[as:set]` or `[as:map]` step when needed. This keeps changes visible on the receiver without changing a key in place.

**[Collection callbacks](../conformance/level-2/array-callbacks.fa).** The checker supplies loops, indexed reads, indirect calls and result updates. The callback expression runs once before traversal. Its checked signature determines which arguments to pass. A failure leaves the loop through the ordinary error path. [Deletion](../conformance/level-2/delete-where.fa) keeps earlier removals. A [custom sort](../conformance/level-2/sort-callbacks.fa) uses adjacent exchanges so that every engine compares the same items in the same order and retains completed exchanges on failure.

**Empty arrays.** The IR requires an item type with values. A store supplies its destination type, including a temporary for an operand whose item type the join supplied. For example, both rows of `[[1], []]` use `Array<Int53>` on JavaScript. An empty array without a destination, as in `[].length` or an equality, uses `Array<None>` in the IR. No element can be observed there.

**[Empty integer ranges](../packages/lowering/tests/programs/empty_range.ir).** A range whose bounds become reversed after generic substitution has type `Never`. An uninhabited parameter, field or item uses `None` storage. No source value can fill that slot. Reading such a place still evaluates the receiver and checks the index. The impossible success path ends in a defensive `stop`. A function result retains `Never` so the call ends its path.

**[Array and string slices](../packages/lowering/tests/programs/slices.ir).** The checker supplies the saved source and two ordered, half-open endpoints. The lowering emits one `slice` for both sequence types. Assignment, argument passing and return use the same value semantics as other arrays and strings.

**[String indexing](../packages/lowering/tests/programs/string_units.ir).** A successful read uses `unit_at` for `[]` and `get`, or `code_unit_at` for the integer value of a unit. The ordinary conditional and error paths supplied by the checker keep the read out of a failed access.

**[String iteration](../packages/lowering/tests/programs/for_string.ir).** A `for` reads `length` from the saved text before the loop. Each round reads `code_point_at(text, index)` once. Both a `continue` and the end of the body add the length of that code point to the index. An unnamed binding still holds the point for the increment.

**[Text operations](../packages/lowering/tests/programs/text_operations.ir).** A checked transformation evaluates the receiver and arguments once in written order and emits one `Value::Transform`. A default fill or separator is already an operand. [UTF-8 conversion](../packages/lowering/tests/programs/utf8.ir) uses the unary operations `encode_utf8`, `decode_utf8` and `decode_utf8_lossy`. Strict decoding stores the result once. An integer result takes the checked error path with the position of the malformed subsequence.

**[Structural records](intermediate-representation.md#structural-records).** An existing object goes directly to a [store, argument or comparison](../packages/lowering/tests/programs/structural_objects.ir). A `record` constructor takes its field positions from its destination. When a literal has different fields or a different order, the lowering builds it in a temporary of its own type first. The ordinary store then selects the fields by name. This happens when [two branches](../packages/lowering/tests/programs/record_branches.ir) give different literals and the checker infers the type that accepts both.

**Spreads and updates.** The source of a spread is an operand of the literal at its place in the written order, read as a place: a local or a field of one where it is, any other expression in a temporary. When a later value can change it, each field it gives is saved in a temporary at this point ([a local](../packages/lowering/tests/programs/spread_local.ir), [a call](../packages/lowering/tests/programs/spread_call.ir), [two spreads](../packages/lowering/tests/programs/spread_twice.ir), [a source changed later](../packages/lowering/tests/programs/spread_changed.ir)). Each field it gives is then the operand `source.field` of the record, in the order of the type. A source whose fields are all replaced is still evaluated. An update is no form of its own: the checker gives a `do` block that declares each value in an unnamed local, then assigns each field, so the IR holds `local %0: T = value` for each value, then `target.field = %0` ([a swap](../packages/lowering/tests/programs/update_swap.ir), [a nested object](../packages/lowering/tests/programs/update_nested.ir)).

**[Narrowing and `??`](checker.md#516-narrowing-and-).** A read whose type is not the type of its local, an optional that the checker proved present or absent, is copied into a local of the type of the read: `local %1: Int8 = found`, the store where the interpreter verifies the proof. It goes to its destination directly when it has one (`let value = found` declares `value` from `found`), and to a temporary as an operand, an argument or a printed value ([example](../packages/lowering/tests/programs/narrowed_read.ir)). An object read narrowed is not copied: equality and printing, the only operations that read an object, accept an optional record, and a [path crosses an optional record](intermediate-representation.md#records) that the checker proved present, so `found.x` is read and assigned on the local itself and `found` goes to a store, an argument or a result as the place it is ([example](../packages/lowering/tests/programs/optional_object.ir)). `left ?? right` evaluates its left side once, tests it with `equal(…, none)`, declares its result without a value and writes an `if`, as `and` and `or` do: the right side is evaluated in the first block only, and the second one assigns the left side, an optional that goes into the inner type ([example](../packages/lowering/tests/programs/fallback.ir)). A chain is lowered link by link, from the left.

```
-- find(1) ?? fallback()
local %0: Int53? = call find(1)
local %1: Boolean = equal(%0, none)
local %2: Int53
if %1 {
	%2 = call fallback()
} else {
	%2 = %0
}
```

**[Safe access](checker.md#521-safe-access).** The checked program holds a receiver once and tests it against `none`. A [field read](../packages/lowering/tests/programs/safe_access.ir) assigns either `none` or the field to a result local. A [second guard](../packages/lowering/tests/programs/safe_access_twice.ir) nests inside the present branch. For a [safe call](../conformance/level-2/methods/safe-access.fa) this branch contains the arguments, defaults, call and following steps. A call returning `Void` needs no result local.

**An operand that a later operand assigns** is read into a temporary first. Only an `if`, a `catch`, a `do` or a `loop` used as a value can hold an assignment ([example](../packages/lowering/tests/programs/do_order.ir)), so the case is rare.

```
-- x + if ready { x = 1; 2 } else { 3 }
local %0: Int53 = x
local %1: Int53
if ready {
	x = 1
	%1 = 2
} else {
	%1 = 3
}
local %2: Int53 = add(%0, %1)
```

The rule holds for every list of operands: the two sides of an operation, the arguments of a call, the links of a chain, the parts of a template.

**A chain of comparisons** tests each link only when the previous one is true. The middle operand is evaluated once.

```
-- a < b() <= c
local %0: Int53 = call b()
local %1: Boolean = less(a, %0)
if %1 {
	%1 = less_or_equal(%0, c)
}
```

**`and` and `or`** evaluate their right side on one path only.

```
-- a and b()                        -- a or b()
local %0: Boolean = a               local %0: Boolean = a
if %0 {                             local %1: Boolean = not(%0)
	%0 = call b()                   if %1 {
}                                   	%0 = call b()
                                    }
```

**A template** evaluates its parts in the written order. Each part that is not a string becomes text with `to_text` as soon as it is evaluated, then joins what precedes with `concatenate`. A template with one string part is that part. An empty template is `""`.

```
-- "fib({i}) = {fib(i)}"
local %0: String = to_text(i)
local %1: String = concatenate("fib(", %0)
local %2: String = concatenate(%1, ") = ")
local %3: Int53 = call fib(i)
local %4: String = to_text(%3)
local %5: String = concatenate(%2, %4)
```

**An `if` used as a value** declares a local without value, and each block assigns its result. A block that never completes assigns nothing.

```
-- if c { 1 } else { 2 }
local %0: Int53
if c {
	%0 = 1
} else {
	%0 = 2
}
```

## 4. Statements

| Statement | IR |
| --- | --- |
| `let x = value`, `mutable x = value` | The statements of the value, whose last operation declares `x`: `local x: Int53 = add(a, b)` |
| `use x = value` | Evaluate the path once and declare a borrowed local with `borrow x: Type = place`. |
| `mutable use x = value` | Bind the same way. Later `reuse x = value` emits `reborrow x = place` or `reborrow x = none`. |
| `x = value` | The statements of the value, whose last operation assigns `x` |
| `items[index] = value` | The index, then the statements of the value, whose last operation assigns the place `items[index]` |
| `line.start.x = value` | The statements of the value, whose last operation assigns the place `line.start.x` |
| An expression | Its statements. A result that nobody reads still gets its temporary. |
| `if c { … } else { … }` | `if c { … } else { … }` |
| `loop { … }` | `loop @0 { … }`. Used as a value, `local %0: Int53` before it, without a value, as for an `if` value |
| `do { … }` | The statements of the block in place, then its result written to the destination of the `do`, which needs no temporary of its own |
| [`while let item = value { … }`](../packages/lowering/tests/programs/while_let.ir) | Evaluate the source once inside the loop, break on `equal(value, none)`, then copy into a local of its narrowed type before running the body. |
| `while c { … }` | `loop @0 { local %0: Boolean = not(c)`, `if %0 { break @0 }`, then the body `}` |
| `for i in start..end { … }` | `local i: Int53 = start`, the end read once, then `loop @0 { local %0: Boolean = less(i, end)`, `local %1: Boolean = not(%0)`, `if %1 { break @0 }`, the body, then `i = add(i, 1) }` |
| `for parallel item in items { … }` | The same loop, with [`parallel(i to end)`](intermediate-representation.md#26-statements) after its label. The rules of its rounds are [below](#rounds-of-a-parallel-loop). |
| `break`, `continue` | `break @0`, `continue @0` with the label of the innermost loop. In a `for`, the statements that advance the counter come before the `continue`. |
| `break value` | In a loop value, the statements of the value, whose last operation assigns the local of the loop, then `break @0`. In a `loop` used as a statement, the value is evaluated, then dropped. |
| `return value` | The statements of the value, then `return operand` |
| `assert c` | On the false branch, `assertion_failed "c"(value) at line:column` at the first character of `assert`. A comparison supplies its left and right operands. |
| The result of the body of a function | The same as `return value` |

A function returning `Void` can reach the end of its block without `return`. An integer entry returns its status explicitly.

A `break` or a `continue` in the condition of a `while` or the bounds of a `for` belongs to the surrounding loop.

**[Destructuring](../packages/lowering/tests/programs/destructuring.ir).** The checked declarations save the source once and read fields or items from that value. When the source is a local or a part of one, holds plain data and no default can run between two names, they read it where it is, so that [a block follows only the named parts](../conformance/level-6/fields/patterns.fa). A [member](../conformance/level-3/references/destructured-members.fa) stays in its union, like a field in its object: the other names are read from there, and a structure needs [a written copy](../conformance/level-3/references/destructured-members-error.fa). A rest binding builds the remaining record or takes an array slice. A [parameter pattern](../packages/lowering/tests/programs/parameter_pattern.ir) reads the incoming local at function entry. In a [map loop](../packages/lowering/tests/programs/iteration_patterns.ir), a key and value can name the two tuple slots at the current position. A write through the value binding then updates the map.

**[A `for` over an array](../packages/lowering/tests/programs/for_array.ir).** The checker supplies the counter and a binding to the indexed place. This binding always follows the item. The operand order check compares root locals, so a later write through the item preserves an earlier read of the array and vice versa.

**Assertions.** A chain guards each comparison separately, while both operands of that link are in scope. Failure ends the path, so the next link runs only on success. A conjunction checks its parts in order. A disjunction evaluates its second operand only if the first is false. A type test reports the subject held by the checker. A report never repeats a call or re-reads an operand that a later one changed ([example](../packages/lowering/tests/programs/assert.ir)).

**[Array membership](../packages/lowering/tests/programs/array_membership.ir).** Read the left operand, then evaluate the whole array even if the first item will match. The loop counts from zero to the length, returning true at the first `equal`. An empty array yields false. The same equality handles nested values, NaN and signed zero.

**[A stored range](../packages/lowering/tests/programs/range_values.ir).** A record holds both optional endpoints and the flag `includesEnd`. A `for` saves this record before the loop. It stops with “range has no start” if the lower endpoint is absent. A membership test evaluates the integer before the record and compares it with a present lower bound. Both operations accept an absent upper bound, compare strictly below a present one and use `includesEnd` on equality. At the end of a round or on `continue`, equality with the end means the last included integer has run. The loop leaves before incrementing. An open end still needs an overflow check.

**A `for` over a range.** Lower the start into the counter, a temporary when the name is omitted. Read the end once, [saving a local](../packages/lowering/tests/programs/for_exclusive.ir) if the body can assign it. The loop is the one of a `while`: it tests `i < end`, or `i <= end` for `..=`, before each round.

The counter advances at the end of the body, when the body completes ([section 5.10](checker.md#510-for-over-a-range)), and before each [`continue`](../packages/lowering/tests/programs/for_jumps.ir). The same statements are written at each of these places, so that the IR needs no jump forward and a `for` costs what the `while` written by hand costs. Decided by Fable on 2026-12-20: a second loop that runs the body once, which a `continue` leaves to reach one increment, wraps every body and shows in the JavaScript as `while (true) { …; break }`.

For [`..=`](../packages/lowering/tests/programs/for_inclusive.ir), advancing leaves the loop at `i == end` before adding one. Neither bounded form can overflow. An [open range](../packages/lowering/tests/programs/for_open.ir) has no test and its addition has `or stop "Integer"` at the first character of the range. The engines see only the ordinary IR of loops, comparisons and addition.

**Writing to the named value.** A declaration receives the last operation of its value directly, whatever the value: an `if`, a `catch`, a `loop`, an `and`, an `or` or a chain use the declared local in place of their temporary, and a `do` gives the declaration to its result, because the value cannot read a local that does not exist yet.

An assignment receives it directly only when the value is one operation. An `if`, a `catch`, a `loop`, an `and`, an `or`, a `??` or a chain goes through a temporary, then `x = %0`: the value may read `x` after its first step wrote it. A `do` gives the assignment to its result, which follows the same rule, since its statements have run.

```
-- flag = other and flag
local %0: Boolean = other
if %0 {
	%0 = flag
}
flag = %0
```

### Held operands

A later operand can change the place that an earlier one names. The [rule for the user](../documentation/advanced/reference-checking.md#evaluated-before-used-after) depends on the type of the earlier operand:

| Earlier operand | What the operation reads |
| --- | --- |
| A number, a text or another value without parts | The value at evaluation, [saved in a temporary](../packages/lowering/tests/programs/argument_order.ir) |
| A record or a collection | The place when the operation runs. The builder [borrows it](../conformance/level-3/references/held-receivers.foreign.fa) at evaluation, with its indices saved. |
| A part of a literal, or the fields and items of a [spread](../conformance/level-3/references/spread-order.fa) | The value at evaluation, since the literal [stores it at once](../conformance/level-3/references/held-values.foreign.fa) |

`Builder::before` lowers an operand of an operation and `Builder::stored` a part of a literal. Neither copies a resource.

### Local references

A [copy](../packages/lowering/tests/programs/explicit_copy.ir) materializes its operand before later operands can change it. An explicit copy of a place reaches the IR as `copy(place)`. A constant already has a value of its own.

A [borrow](../packages/lowering/tests/programs/borrowed_places.ir) retains the original root. A later index that [writes an earlier selector](../conformance/level-3/references/index-effects.fa) requires saving that selector first. A read of an alias and a write to its owner have the same ordering dependency. A `reuse` also counts as a write to the binding for this purpose.

The checked [array lookup](../conformance/level-3/references/optional-lookup.fa) supplies a position, with −1 for a miss. An [array search](../conformance/level-3/references/find-nested.fa) reads the same receiver as its borrow. Its callback traversal records the first matching position and stops. Lowering tests for a nonnegative position and emits a [guarded borrow](intermediate-representation.md#ownership-and-cleanup). A miss reads as `none` and the item is never loaded. An optional item that exists retains its complete storage type.

A [function that returns a reference](../conformance/level-3/references/returned.fa) returns a [selection](intermediate-representation.md#references-returned-by-a-function) relative to the owner that its interface names. Each branch assigns its own selection, and the caller resolves the result against the argument it already bound. A [dependent parameter](../conformance/level-3/references/dependent.fa) makes the opposite trip: the caller selects and the callee resolves on entry. A `reuse` that changes the projection goes through the same representation.

### Observers

The [builder](../packages/lowering/src/observers.rs) writes the code of an observer as a closure, and never says what makes it run again.

| Source | IR |
| --- | --- |
| `watch { … }` | `local %0: Observer = observer()`, the closure of the block, then `call observer.watch(%0, move %1)`. The scope around the statement owns `%0`. |
| `derived total = …` | A record `{ value: none, watch: observer() }`, then `call observer.derive(total.watch, move %1)`. The closure also borrows the record, where it stores the value. The later passes know a derived value by the field `watch`: this name is a keyword, so no object of a program has it. |
| A read of `total` | `call observer.refresh(total.watch)`, then the place `total.value`. Two refreshes in a row are one. |
| `subscription.stop()` | A block that takes the subscription and ends |

The checker has marked the captures. One written as a copy enters the closure as a value, and any other is a borrow of the place, whatever its type. A closure [lent to a component](checker.md#components) borrows its places in the same way. A local function that an observer calls follows the same rule for its own captures, [through any number of functions](../conformance/level-6/functions/captured-functions.fa), so both read the same place.

Any write can change a derived value. An operand that reads one is therefore [held](#held-operands) as soon as a later operand writes something.

## 5. Ownership

The [ownership pass](../packages/lowering/src/ownership/mod.rs) runs last, on the complete IR of the program. Expression order, joins, loops and handlers are explicit there, so one analysis serves every construct. It decides each transfer and each destruction, and reports the errors that depend on them (`MEM002` to `MEM004`, `REF001`). The [rules for the user](../documentation/advanced/memory-management.md) say what a store means. This section says how the compiler finds it.

The representation forgets distinctions that ownership needs, such as the destructor of an object. The builder keeps the checked type and the location of each operand in [notes](../packages/lowering/src/ownership/notes.rs) beside the statements.

**Flow.** The [graph](../packages/lowering/src/ownership/flow.rs) gives each statement a success edge and a failure edge. An assignment takes effect on the success edge only, so a failed call leaves its destination as it was.

**Places.** Each read and write [resolves its aliases](../packages/lowering/src/ownership/places.rs) to a place of the owner. Fields are independent. An item stands for its whole collection, which cannot be left with a hole.

**Decisions.** Each stored operand is one of three categories:

| Category | Store |
| --- | --- |
| Ordinary, such as a number or text | A plain read |
| Structure, such as an array | A move if no path reads the place before replacing it. Otherwise the source must say `copy`. |
| Unique, a resource with a destructor | A move. Any later use is an error. |

A later read counts through an alias, and through a [closure that borrowed the place](../packages/lowering/src/ownership/captures.rs) and runs later. A closure borrows its captures when it is only called or lent, and a value [without one of its fields](../conformance/level-3/moves/capture-after-move.fa) can be one of them if the closure only reads the others. It owns them once it is stored, returned or thrown.

**A part of a parameter.** A function can move a structure out of a [parameter that it changes](../conformance/level-3/moves/replaced-field.fa), such as `let items = queue.items`, if it gives this place another value. Once the usual rules accept the move, the pass follows the paths from it up to a replacement of the place. A path that first meets the end of the function, an error that nothing catches or a wait is [refused](../conformance/level-3/moves/replaced-field-errors.fa), because the code around the function would see the place without a value. No other code can look in between: a call that could reach the argument another way is refused where it is written (`REF013`). A resource still needs its owner, since the store that replaces it would destroy it.

**Temporaries.** A name that the lowering introduced to order operands is [not a store](../packages/lowering/src/ownership/temporaries.rs). It becomes a borrow, a view of fewer fields, or a copy when the source can change before the name is read. A stored lookup such as `const last = items.last()` transfers the item on a hit and leaves `none` on a miss.

**Branches.** The result of a conditional can show data of a resource [created in a branch](../conformance/level-3/destroy/branch-temporary.foreign.fa). Its temporary is [declared before the conditional](../packages/lowering/src/branches.rs) and assigned in the branch, so it lives to the end of the statement as it would outside a branch. A resource that moves into the result needs no such name. A `provide` keeps the temporaries that its value shows to the end of the block.

**[Array loops](../packages/lowering/src/ownership/iterations.rs).** For a sequential loop that binds a whole item, the pass tests the last use where the loop reads the length. It treats the item as a fresh local in that test, so reads through the item do not keep the array live. Other reads still count, including through aliases, handlers and back edges. A store or an `await` that needs the item also needs any enclosing item that owns its array. Read-only loops keep borrowing.

The loop moves the array into a temporary and reverses it in place once. Each round takes the last element in constant time, in the original order. The normal ownership pass checks the resulting moves. The temporary ends with the loop, with a destructor that visits the remaining items in their original order on every exit.

**Projections.** A store in a type with fewer fields can drop a resource that the destination does not see. The pass [records what is omitted](../packages/lowering/src/ownership/projection.rs), and the cleanup destroys it at the store.

**Cleanup.** Once every transfer is known, the pass [inserts the destruction](../packages/lowering/src/ownership/cleanup.rs):

- `defer_drop` after the declaration of a local that owns a resource, unless the value always leaves before the first possible exit
- `drop_if_live` at the end of a temporary's source statement or of a scope that the lowering flattened
- `finalize` before a store that replaces a resource

A type that contains resources gets one generated destructor, `%cleanup`, which calls the destructor of the type and then those of its fields from the last to the first. An insertion in a table of resources calls a generated `%put`, which also destroys the row that the table does not keep. A recursive type schedules its children with `defer_child`, so the depth of a value never uses the stack of the engine.

**An `await`** takes the task from its place. The builder borrows the handle, waits, then reads its outcome. The pass treats this read as the move of the whole place, which stays where it is.

**The end of a scope.** The end of a block drops its last local first. A local that the lowering flattened into the block, like one of a `do`, can end before another that stays: the block then [drops it explicitly](../packages/lowering/src/ownership/cleanup.rs), even after its last statement.

### Loans of tasks and observers

A task uses the places that its start lent to it until it ends. An observer does the same with the places that it follows. A [second pass](../packages/lowering/src/ownership/loans/mod.rs) follows both through the assembled program, when every function has its final code. A program that starts no task, declares no observer and has no parallel loop skips it.

| The code | A task uses the place | An observer follows it |
| --- | --- | --- |
| Reads it | Refused if the task changes it (`REF013`) | Accepted |
| Changes it | Refused (`REF013`) | Accepted: this is what an observer waits for. Refused if the change can [take the followed part away](#parts-that-go-away) (`REA006`) |
| Moves it | Refused (`REF013`) | Refused (`MEM002`), except in a `return`, which ends the observer first |
| Leaves its scope | Refused if the task can last longer (`CONC018`) | Refused if the observer can last longer (`REA006`) |
| Gives it to a task | Refused if one of the tasks changes it (`REF013`) | [Refused if the observer changes it](../conformance/level-6/watch/changes-what-a-task-uses-errors.fa) (`REF013`), because it can run at any wait |

- **The state** before each statement gives, for each owner, the loans of the tasks that it can hold. A loan is a place with its fields, whether the task changes it, and the statement where it began. A task moves with its loans. A record or a collection adds up those of its parts.
- **A task ends** when its owner is dropped or replaced, or when the code awaits or cancels it. A place that can hold several tasks keeps the loans of all of them, because one end does not say which task it was.
- **A summary** describes each function to its callers: which arguments the tasks of its result use, which ones it leaves in a parameter or in a module value, and what it changes. The pass takes the called functions first, then again those that name a function whose summary has grown. A program without recursion needs one round, and recursive functions need no declaration. Functions that call each other could go one step deeper into a value [at each round](../conformance/level-6/functions/recursive-values.fa): in such a [cycle of calls](../packages/checker/src/graph.rs), the pass knows the root of a place and no longer which part of it. It also forgets what comes after the eighth step of a path, so that a long chain of functions stays cheap.
- **An unknown function**, called through a value, can keep every task that it receives and lend every argument to the task that it gives. When its result holds observers and no task, these follow the arguments instead. It can also keep them in one of its arguments, even [beside a part of the same value](../conformance/level-6/functions/unknown-functions-errors.fa). An argument that the call [converts](../conformance/level-5/loans/smaller-types-through-values-errors.fa) or gathers is therefore refused, because this copy ends with the call.
- **A module value that a call gives to a task** can change under the other tasks, which this function does not see. The pass refuses it (`REF013`) when any function changes the value, once every summary is known. The entry runs once, so its own changes follow the order of its statements and only count for the functions.
- **Two tasks can read the same place.** Two tasks that change it conflict, and so does one that changes what the other reads. The values of the modules that a task [names itself](../conformance/level-5/loans/module-values-in-turns.fa) are not loans: each turn sees the current value, and the checker forgets what it knew of them at each wait.

A [`shared` parameter](intermediate-representation.md#22-function) names a part of another parameter or of a module value. The callers know which part, so the pass takes them first and gives it to the called function. A task that uses the place by one name then forbids [a change by the other one](../conformance/level-5/loans/two-names-errors.fa), and so does [an observer](../conformance/level-6/functions/two-names-errors.fa).

The points above hold for an observer too: its subscription is its owner, and the end of the subscription frees the places. A run can also [keep a subscription or a task elsewhere](../conformance/level-6/subscriptions/kept-by-blocks.fa), in a place around the block. The pass applies this where the block is declared, as for a call. What the block leaves then counts as long as the block exists, because each run can leave it again.

An event handler can run at any wait too. A closure that changes places of the function and loses its name, because a record, a result or a call keeps it, counts from there as a block that changes these places, until the end of the function.

The places of a component are shared like the values of the modules: [its handlers and its tasks](../conformance/level-6/components/tasks-errors.fa) take turns to change them. A task that the component keeps therefore uses them as an observer does. The checker marks the parameter that receives such a place [`live`](intermediate-representation.md#22-function), and the pass only refuses a task that can outlast the place.

A function without captures, given as it is to a call, is [`static`](intermediate-representation.md#31-running-a-function): it owns nothing, so its place can last as long as the program and an observer [can keep it](../conformance/level-6/functions/function-arguments.fa). A name such as `let kept = show` is a local like another one: an observer that follows it [can't outlive it](../conformance/level-6/functions/function-arguments-errors.fa).

A call that converts an argument to another type lends a copy that ends with the statement, so a function that gives back an observer of this argument is refused (`REA006`). So does a call that gathers arguments: the native code copies them into an array, and back into their places at the end of the call. A function that waits and changes such a copy is therefore refused when an observer follows the place of the [converted argument](../conformance/level-6/functions/converted-errors.fa) or of the [item](../conformance/level-6/functions/variadic-errors.fa) (`REF013`), because the observer would read the old value meanwhile. It is also refused when the argument is a [module value that a function names](../conformance/level-5/loans/copies-of-module-values-errors.fa), because another task could read the old value. A call through a value counts as this one when [any function of the same type used as a value](../conformance/level-6/functions/converted-functions-errors.fa) changes such a copy.

The pass also follows the functions given to a parameter that [declares no error](intermediate-representation.md#24-operands-and-constants). A failure crosses the functions in between and arrives at the call that gave the function, but a task has no such call. So a function that can fail is refused where [a task could call it](../packages/lowering/src/ownership/loans/callbacks.rs) (`E-ERR-3`).

The errors stand at the statement that conflicts, with a note at the start of the task. The sites of the statements come from the notes of the builder. A function that came from an earlier build or from another part of the build has none: the pass then answers with an empty list, and the [driver](../packages/driver/src/project.rs) checks everything again to place the error.

#### Parts that go away

An observer kept after a call can follow a part of a place. A loan has the path of this part: its fields, and a step that stands for an item or for the value of an optional or of another union. A change above such a step can destroy the part while the place stays, as `rows.clear()` does with `rows[0]`. The pass [refuses the observer](../conformance/level-6/references/removed-parts-errors.fa) (`REA006`) when the function makes such a change, or when any function does for a module value. A change inside the part [stays accepted](../conformance/level-6/references/kept-parts.fa), such as `rows[0].name = "new"`. So does [a new item](../conformance/level-6/references/growing-collections.fa) in a collection that moves no other one: a map, a set, a growing or an inline array.

- **An optional reference** such as `todos.get("a")` names the entry itself, whose type is not optional: a change of [a part of this entry](../conformance/level-6/references/optional-references.fa) doesn't take it away. An optional parameter receives [a copy that ends with the call](../conformance/level-6/references/optional-references-errors.fa), because native code stores an optional in another form.
- **A slice** has its bounds in the local that names it, so an observer that follows a slice can't outlive this local. A function that returns a slice of its parameter gives [such a local to its caller](../conformance/level-6/references/returned-slices-errors.fa). A `reuse` of the name changes these bounds, so an observer can't follow the slice through it.
- **A derived value** has a new value after each change of what it reads. An observer can't follow the present one (`REA006`).

Code that uses a derived value with its observer can compute it again, so it also reads the sources of this value. A task that receives or captures a derived value [needs these sources](../conformance/level-6/derived/given-to-functions-errors.fa) until it ends, whichever [function starts the task](../conformance/level-6/derived/relayed-to-tasks-errors.fa), and nobody else can use the derived value while a task changes one of them (`REF013`).

### Rounds of a parallel loop

The rounds of a `for parallel` run at the same time, on [several threads](threads.md#the-rounds-of-a-loop). The [loans pass](../packages/lowering/src/ownership/loans/rounds.rs) checks each such loop once the functions have their summaries. It collects what the body reads and changes, in its statements and through each function that they can run, then compares every change with everything else:

- **A change of what the round declares** is free, and so is one of the contents of a cell, which [has a lock](threads.md#with-several-threads).
- **A change of a place whose path takes an item at the counter**, such as `items[index].score`, belongs to the round. Any other use of the same place must go through the same item. Only its length can be read otherwise, since a round can't change it.
- **Any other change is refused** (`CONC023`): a local of the function, a module value, a requirement, the item of a neighbour.
- **A value that observers can follow** can't change, even in the round's own item (`CONC023`). The types tell which places are `state`, because the [reactivity pass](#reactivity-pass) runs later.
- **A task, an observer or a derived value** is refused (`CONC022`), here or in a function that the round calls. A blocking call can start tasks, which end with it, but can't leave a detached one.
- **A name** moved by `reuse` can lead to any item, so a change through it is refused. So is a slice that the round makes. Two slices of one array have different first items, so the items of a slice only belong to the round under the name of this slice.
- **A copy of the counter**, as `try items[index] = …` makes to test the index, counts as the counter.

A summary says three more things for the callers:

- **[Its effects](../packages/lowering/src/ownership/loans/effects.rs)**: the values of the modules that it can read or change, whether it uses a task or an observer, and which of its parameters it calls. They include everything that the function can run: what it calls and starts, and the end of the values that it destroys.
- **`shared`** names the parameters whose function runs in rounds. The call that gives this function checks that it changes nothing, reads nothing that the rounds change, and belongs to no thread.
- **`in_rounds`** names the parts of the parameters and of the modules that the rounds change. The call answers for a `state` value among them, and compares them with what a given function reads.

**A function called through a value** is known in two cases: the code shows which closure the value names, and nothing can replace it, or the value is a parameter, for which each call answers. In any other case, such as the field of a record, it stands for every function of its type which the program uses as a value. So a change can't hide in a data structure, at the price of some refusals of correct programs. The type of the called value reduces them: the checker refuses to keep a function that changes a module value or a captured place in a type without `mutates`, so [a call of such a value](../conformance/level-7/parallel/stored-functions.fa) only counts what these functions read. The notes about the source carry this fact, since the types of the IR don't have it, and a function taken from [another build or part](../conformance/modules/level-7/calls-of-files/main.fa) keeps the places of these calls.

### Reactivity pass

The [reactivity pass](../packages/lowering/src/reactivity.rs) runs last, on the whole program. It adds the [sources](intermediate-representation.md#36-reactivity) of the places that an observer can follow, what each observer reads and what the program changes. An engine then runs these statements and guesses nothing. A program without an observer skips the pass.

**Places.** A place has one source, in a local just before it. A path of steps leads from there to each part, so an object never holds a source.

| Place | What an observer can follow |
| --- | --- |
| A local with `state` | All of it |
| Another local whose type has `state` fields | These fields, and the values that hold them: `todos` when `todos[0].done` is a `state` field, but not `todos.length` |
| A parameter that is no copy | What the place of the caller allows |
| A parameter that the function changes and that an observer of the call reads | All of it. It behaves as a `state` value during the call: the function makes a source when the caller gives none. |
| A value of a module | What the local that it comes from allows. Its source is another value of the module. |
| A derived value | Nothing: only its computation changes it, and the engine knows its readers |

**Names.** A name with a fixed path stands for this path from its owner. One that moves, or that goes through a variable index, has a [handle](../packages/lowering/tests/reactivity/names.observed.ir) of its own. A function receives the handle of a place in a parameter just before it. The call gives `none` for a [plain place](../packages/lowering/tests/reactivity/plain-arguments.observed.ir). Each function has one version, and all the functions of one type receive the same handles.

**Selections.** A [selection](intermediate-representation.md#references-returned-by-a-function) is a name like the others, and its handle goes with it.

- One that a caller gives leads to a part of a parameter. When the function makes the source of this parameter itself, the handle [stands for both](../packages/lowering/tests/reactivity/selections.observed.ir).
- One that a function returns leads to the part that this function selects, when it is always the same: `counter.count` for a [reference of a module](../packages/lowering/tests/reactivity/module-selections.observed.ir), `rows[0]` for a function that gives the first item. An index that the function computes means nothing to its caller, for whom the part is an unknown item.

**Followed parameters.** A function can leave an observer in its result or in a parameter that it changes. The pass writes [`followed`](intermediate-representation.md#22-function) before each parameter that an observer reads and whose value has parts, in this function and in [all those of its type](../packages/lowering/tests/reactivity/followed-parameters.observed.ir). A number or a text is read at the call. One that a local function [captures for its observers](../conformance/level-6/functions/followed-numbers.fa) comes as a place instead: the builder writes `followed` there, and so does each function that relays it.

**Who has a source.** The pass draws an edge from each place to the names that a statement or a call gives it, then follows the edges until nothing moves:

1. Upwards, which parts the names read for an observer, and which ones they change. Only the functions that the code of an observer can reach read for it.
2. Downwards, which parts of the place are reactive.
3. Downwards, whether the place is both read and changed. A constant `state` value costs nothing.

Each test of a file makes the module values again, for the same functions. So the local of one test counts as the local of the others.

**Reads.** `read` stands before the statement that looks at the part, once until the part can be another one.

| The code | It reads |
| --- | --- |
| Uses a value or a field | This value or this field |
| Uses `names.length` | `length` |
| Tests an index, or searches a key | Whether this item is there: `present` |
| Tests an index that [counts from the end](../packages/lowering/tests/reactivity/signed-indices.observed.ir) | `length`. The code tests the sign first when only the run knows it |
| Gives the length to the error of a missing item | `length`, unless the handler doesn't use its error |
| Tests `is none`, or the kind of a value | `present` |
| Goes over a collection, or gives it to a built-in | The whole collection |

**Changes.** An assignment of a number, a text, a Boolean, a choice between these or a member of a named union [whose data is one](../conformance/level-6/watch/equal-members.fa) compares first, and an equal value changes nothing. The code doesn't store it either, so that what a derived value computed from the one before stays right: `-0.0` equals `0.0`.

| The code | It changes |
| --- | --- |
| Assigns a place | This place |
| `push`, `pop` | `length` and the last item. An empty `pop` changes nothing. |
| A `push` of several items | `length` and each new item. An empty list changes nothing. |
| `swap` | The two items |
| `sort`, `reverse` | `items` |
| `insert`, `delete`, `take` | `length` and `items` |
| Puts an entry in a table | The value of the entry, or `length` and the item when it is new |
| Removes an entry | `length` and the item |
| Gives a place to [a function of C](foreign-code.md) that changes it | This place, after the call |

**Coarse parts.** An observer can run once too often there, and never misses a change:

- A part that no path names stands for the nearest part around it that has a path. This is what a [computed index](../packages/lowering/tests/reactivity/unknown-places.observed.ir) of a returned reference gives, or a slice, or a key that is neither an integer nor a text.
- A function that receives such a part gets a [source among others](intermediate-representation.md#sources), and so does one that receives several places in a variadic parameter: a change of one item is a change of all these places.
- A function that receives `state` places, and also plain ones that have `state` fields, follows every part of both. So does one that sees a place [without its `state` fields](../conformance/level-6/fields/views.fa).

**Incremental builds.** What a caller gives can change without a change of the function. So a lowered program [keeps its form before the pass](../packages/lowering/src/assembly.rs), from which the next build takes its functions. A function that the pass writes as in the earlier build is the same object, so the engines reuse their work.

#### Blocks that change what they read

A [check](../packages/lowering/src/reactivity/conflicts.rs) before the pass refuses them (`REA003`). It follows the code of each `watch` block through the functions that it calls, with the place or the function that each parameter and each captured value stands for. In a local function, a place keeps [the name of the local that it comes from](../conformance/level-6/watch/changes-through-local-functions-errors.fa), so the errors name what the source names. A [name that `use` gives to a module value](../conformance/level-6/watch/changes-by-another-name-errors.fa) stands for this value.

- The code of a derived value that the block reads counts for its reads.
- The cleanup function counts for its changes, and so does another block that the run declares.
- What the run creates does not count, nor what a task that it starts does later.
- The functions of [the instances on a display](../packages/std/library/ui/Element.display.fa) do not count: a renderer that calls `set` in the function of a property changes what the library reads there, and the program has nothing to repair.

Two uses conflict when the parts can be the same: two items, unless their indices are different constants, but not an item and `length`. To replace an item does not change whether there is one.

The check says nothing where it does not know which function a value holds, such as one stored in an object. It enters each function at most 16 times for one block, so its cost is bounded by the code that the block reaches. A missed error does no harm: a run [never puts its own observer out of date](intermediate-representation.md#observers).

### Blocking calls that can wait

For a page and for Bun, a [check of the whole program](../packages/lowering/src/blocking.rs) refuses them (`CONC020`). It finds the shortest way from each function to `sleep`, to an [async function of the platform](platform.md#a-function-that-waits) or to the [wait of a ticket](threads.md#waiting-with-a-ticket), through the calls and the tasks that it starts, since a blocking call [runs these tasks to their end](intermediate-representation.md#blocking-calls). The error gives the names on this way, without the functions declared inside another one. A blocking call is no part of a longer way: it has its own error.

- An async function called through a name can wait, because the check doesn't know which one it is. Whether a function can be called without `await` thus depends on its own code only.
- A plain function given as an argument counts as called, with those that it captures or returns, even if the callee only keeps it: following each parameter would cost more than an `await` in the source. The check looks for such a function in the locals and in the results of the calls that give them their value.
- The check says nothing of a plain function that comes from a field, a collection or a value of a module. The page then stops when it has to wait.
- The end of a value runs its destructor, which can start a task.
- A test never runs in a page, so its file has no such error.
- A blocking call of an [action](threads.md#workers) is a `block task.wait`, which this check refuses like the others. An action that waits is another worker's code, so it is no part of the way of its caller.
- On Bun, `sleep` can keep the thread, but not a function of the platform. So the check only runs there for a program that has one.

## 6. Tests

A test is a Fa program and the IR text expected for it, for one target. The program reports no diagnostic but the ones it announces, like `-- warning: W-DO-2` on a statement never reached. The harness also checks that every result passes the validator, on every program the checker accepts in its own cases and in the [conformance programs](../conformance/README.md).

A test of the reactivity pass is an [IR program without sources](../packages/lowering/tests/reactivity/) and the text expected after the pass. Its comments say what the program prints when it runs with its sources.

## 7. Decisions

Decided by Fable on 2026-12-20.

- **`while`, `or` and `assert` negate their test with `not`**, then use an `if` without `else`. The other form, an empty block followed by an `else`, saves one statement and reads worse.
- **No constant folding in the lowering.** A dump shows what the source says, and the engines must run every operation anyway.
- **A call of a function of type `Never` is a statement**, with nothing after it in its block: the checked program already holds no statement after one that never completes.
- **`throw` is the statement `throw` on an operand, and `try` leaves no trace** (decided by Fable on 2026-12-20). The checked program holds the errors of each body, which become `throws` on its IR function, the entry included.
- **A temporary for a result that nobody reads.** One rule for every call that returns a value. The JavaScript generator drops the name.
