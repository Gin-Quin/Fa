# Numbers

Fa has four kinds of numbers: **integers**, **floats**, **big integers** and **percentages**.

Most of the time, you only need two types:

- `Integer`: a 64-bit signed integer. It's the default type of integer literals like `12`.
- `Float`: a 64-bit floating-point number. It's the default type of literals like `12.5`.

```fa
let count = 12 -- Integer
let ratio = 0.75 -- Float

let explicitCount: Integer = 12
let explicitRatio: Float = 3 -- a literal adapts to its expected type
```

:::caution
There is no general `Number` type in Fa. Every numeric value has a concrete type, and arithmetic between different kinds of numbers (integers, floats, big integers, percentages) requires an explicit conversion. Integer types of different sizes are not different kinds: they are [ranges](#integer-types-are-ranges) of the same integers. See [conversions](#conversions).
:::

## Literals

Integer literals can be written in decimal, binary (`0b`), octal (`0o`) or hexadecimal (`0x`):

```fa
let decimal = 42
let binary = 0b101010
let octal = 0o52
let hexadecimal = 0x2A
```

Underscores can be used as separators to make long literals readable. They have no effect on the value:

```fa
let population = 8_100_000_000
let mask = 0b1111_0000
let color = 0xFF_88_00
```

A float literal has a `.` with digits on both sides, an exponent, or both. A literal with an exponent is always a float:

```fa
let half = 0.5
let large = 1.5e9
let tiny = 2.5e-3
let million = 1e6 -- a Float
```

The rules of number literals:

- `.5` and `5.` are errors: write `0.5` and `5.0`. (`42.toString()` is a method call on `42`.)
- The prefixes `0b`, `0o`, `0x` and the exponent `e` are lowercase: `0XFF` and `1E6` are errors. Hexadecimal digits can be written in either case (`0xff`, `0xFF`).
- An underscore is only allowed between two digits: `1_`, `1__0` and `0x_FF` are errors. (`_1` is not a number: it is a valid name.)
- The `n` suffix makes a [big integer](#big-integers), on any integer literal: `12n`, `0xFFn`. The `%` suffix makes a [percentage](#percentages), on any integer or float literal: `50%`, `12.5%`.
- A minus sign written before a literal is part of the constant: `let lowest: Int8 = -128` is valid, even though `128` doesn't fit in an `Int8`. It also binds before a method call: `-2.4.abs()` is `(-2.4).abs()`, which is `2.4` (the formatter writes the parentheses).

A literal **adapts to its expected type**: an integer literal to any integer type whose range contains it, to a float type that represents it exactly, or to `BigInt`; a float literal to `Float32` or `Float64`, rounded to the nearest value of the type. In an arithmetic operation, a literal operand adapts to the type of the other operand (`ratio * 2` is a `Float`). A literal never becomes a `Percentage` without its `%` suffix. Without an expected type, an integer literal is an `Integer` and a float literal is a `Float`.

A literal that doesn't fit its type is a compile error:

```fa
let small: UInt8 = 300 -- error: 300 doesn't fit in a UInt8
let huge = 10_000_000_000_000_000_000 -- error: doesn't fit in an Integer. Use `10_000_000_000_000_000_000n`.
let inexact: Float32 = 16_777_217 -- error: a Float32 can't represent this integer exactly
let infinite: Float32 = 1e39 -- error: too large for a Float32
```

## Integers

`Integer` has the range and the native storage of `Int64`. When you need a specific size, use one of the sized integer types:

- `Int8`, `Int16`, `Int32`, `Int64`, `Int128`: signed integers,
- `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128`: unsigned integers.

```fa
let pixel: UInt8 = 255
let fileSize: UInt64 = 1_000_000
```

The `Byte` type is an alias for `UInt8`:

```fa
type Byte = UInt8
```

### Integer types are ranges

Every integer type is a **range of integers** with a storage width:

| Type | Range | Storage |
| --- | --- | --- |
| `Int8` | `-128..=127` | 8 bits |
| `Int16` | `-32_768..=32_767` | 16 bits |
| `Int32` | `-2_147_483_648..=2_147_483_647` | 32 bits |
| `Int64`, `Integer` | −2^63 to 2^63 − 1 | 64 bits |
| `Int128` | −2^127 to 2^127 − 1 | 128 bits |
| `UInt8`, `Byte` | `0..=255` | 8 bits |
| `UInt16` | `0..=65_535` | 16 bits |
| `UInt32` | `0..=4_294_967_295` | 32 bits |
| `UInt64` | 0 to 2^64 − 1 | 64 bits |
| `UInt128` | 0 to 2^128 − 1 | 128 bits |
| `Integer where self is in a..=b` | `a..=b` | 64 bits |
| `Int8 where self is in a..=b`, ... | `a..=b`, within the range of the type | the width of the type |

An `Int8` is an `Integer where self is in -128..=127` stored in 8 bits. So integer types compare by range:

- An integer value is accepted wherever its range fits the expected range, with no conversion: an `Int8` is accepted as an `Int16`, an `Integer where self is in 0..=100` as a `UInt8`.
- Going to a smaller range needs a conversion call, like `Int8(value)`. It can't fail when the compiler proves that the value fits, and `throws ArithmeticError` otherwise. A [narrowing](/control-flow/conditionals#narrowing) is also a proof. The type called must be one range: test a type like `Integer where self != 0` with `is`.
- Conversions between kinds (`Integer`, `Float`, `BigInt`, `Percentage`) are always explicit.
- `Integer` and `Int64` are two types with the same range: a value of one is accepted as the other. They differ on JavaScript only (see [compatibility with JavaScript](#compatibility-with-javascript)), so collections don't mix them: an `Array<Int64>` is not an `Array<Integer>`, convert it with `map((value) => Integer(value))`.

```fa
let a: Int8 = readInt8()
let b: Int8 = readInt8()

let wide: Int16 = a + b -- valid: the result is between -256 and 254
let byte: UInt8 = a -- error: `a` may be negative
let converted = UInt8(a) catch error => 0 -- throws ArithmeticError when `a` is negative

if a >= 0 {
	let positive: UInt8 = a -- valid: here, `a` is between 0 and 127
}
```

### Limiting the values of an integer

A **ranged integer** is an integer type followed by `where` and a condition that each value meets. In this condition, `self` is the value:

```fa
type Month = Integer where self is in 1..=12
type Hour = Integer where self is in 0..24
type NonZero = Integer where self != 0
type Natural = Integer where self >= 0

let december: Month = 12
let midnight: Hour = 0
```

The compiler checks the condition when it compiles the program. Nothing is added to the value, and assigning it never runs a test. A value that the condition excludes is refused, and so is a value that the compiler can't prove:

```fa
let month: Month = 13 -- error: 13 is not in 1..=12

function start = (input: Integer) => {
	let month: Month = input -- error: `input` may not be in 1..=12
}
```

Test an unknown value first, with the name of the type or with a comparison. Both branches keep what the test proved:

```fa
function asMonth = (input: Integer): Month? =>
	if input is Month { input } else { none }

function share = (total: Integer, parts: Integer): Integer => {
	if parts == 0 { return 0 }
	let known: NonZero = parts -- valid: `parts` is not zero here
	total // known
}
```

A condition compares `self` with constant integers:

| Condition | Values |
| --- | --- |
| `self >= 0`, `0 <= self < 10` | a comparison, or a chain |
| `self == 4`, `self != 0` | one value, or every other one |
| `self is in 1..=12`, `self is in ..0 \| 10..` | one [range](/values/ranges), or several |
| `self is 1 \| 2 \| 4` | a few values |
| `self > 0 and self != 5`, `not self < 0` | conditions joined with `and`, `or` and `not` |

Each limit is a literal, a [generic value parameter](/types/generics), a [`static`](/values/declaring-values#compile-time-values) value or an operation on them. A condition can't read a value of the running program, even from a `let`, and can't call a function.

The condition extends to the end of the type. Put it in parentheses inside another type, before a `?` and as the result of a function:

```fa
type Reading = {
	month: Integer where self is in 1..=12
	score: (Integer where self is in 0..=100)?
	source: String | (Integer where self > 0)
}
function count = (): (Integer where self >= 0) => 0
```

Without parentheses, a `where` after a result is a [precondition](/functions/contracts) of the function, which limits its caller: `(n: Integer): Integer where n >= 0 => n`.

To declare a non-negative integer, prefer `Integer where self >= 0` over an unsigned type: unsigned types are meant for binary data and fixed-size formats.

The compiler propagates the range through your program, which lets it reject impossible code and remove redundant checks:

```fa
let value: Integer where self >= 20 = get20OrMore()

-- compiler warning: the condition is always false
if value < 20 {
	console.log("Value is less than 20")
}
```

```fa
let value: Integer where self >= 4 = get4OrMore()

let array = [1, 2, 3]

-- compiler error: the index is out of bounds
let item = array[value]
```

Assigning a wider range into a narrower one is rejected until you narrow it:

```fa
mutable foo: Integer where self <= 100 = getIntegerLowerThan(100)
mutable bar: Integer where self <= 200 = getIntegerLowerThan(200)

-- compiler error: bar may not fit in an `Integer where self <= 100`
foo = bar

-- you first have to check that bar is lower than 100
foo = if bar <= 100 { bar } else { 100 }
```

Ranged integers are the mechanism behind Fa's [smart bound checks](/collections/arrays#smart-bound-checks) and its [division by zero guarantees](/operations/arithmetic#division-by-zero).

### Ranges through arithmetic

Ranges propagate through arithmetic: the result of an operation has a range computed from the ranges of its operands.

```fa
let a: Integer where self is in 0..=10 = getSmallNumber()
let b: Integer where self is in 1..=5 = getTinyNumber()

let sum = a + b -- an Integer, known to be between 1 and 15
let product = a * b -- an Integer, known to be between 0 and 50
```

The range of a result is checked against the type it goes to:

- When the result is assigned to an annotated value, or passed where a type is expected, its range is checked against that type, as described in [overflow](#overflow).
- An unannotated value gets the **base type** of its operands: `let s = x + y` with two `Int8` operands is an `Int8`, checked at runtime when the result range doesn't fit. The base type of a ranged integer is the type before `where` (`Integer` for `Integer where self >= 0`). When the operands have different base types, the result gets the one whose range contains the other (`Int8 + Int32` is an `Int32`, `Int64 + Integer` an `Int64`); when neither does (`Int8 + UInt8`), annotate the result. A comparison, a `/`, a printed value, a value written in a template or the number that a [comparator](/collections/arrays#ordering-and-deletion) gives uses the exact result and needs no annotation.
- A literal operand contributes its exact value, even when it doesn't fit the other operand's type: `a + 1000` with `a: Int8` is valid in `let total: Integer = a + 1000`.
- The value also keeps the computed range as a fact (see [inferred types](/values/declaring-values#inferred-types)), as long as it isn't mutated.

### Range analysis

To decide whether an index is in bounds, a divisor is non-zero or an operation can overflow, the compiler uses a **fixed set of rules**. Every version of the compiler, on every target, accepts exactly the programs these rules accept. An index or a divisor that these rules can't prove needs `try` or `catch`; an overflow they can't exclude is checked at runtime.

1. **One interval per integer place.** It comes from the type of the place, from the value it was initialized with or assigned (a literal is an exact value) and from interval arithmetic on the operators.
2. **Conditions refine the interval** in the branches of `if`, `while` and `when`: a comparison with a constant or with a place whose interval is known, an `is` with a range, and `==` or `!=` with a literal. An excluded value (`if divisor != 0`) is kept as such.
3. **Lengths.** The length of a collection is known from its literal (`[1, 2, 3]` has 3 items), and the length of a string from its literal (`"Fa"` has 2 characters), until the collection or the string is mutated. The rule holds for nested literals: `[[1, 2], [3, 4]]` has 2 items of 2 items each, as long as the value keeps the type of its literal. These relational facts are kept:
	- `index < collection.length` inside `for index in 0..collection.length` and `for item, index in collection`,
	- `index < collection.length` after a guard `if index < collection.length` (or in the `else` of its negation); the guarded expression may be a place or a place plus or minus a constant (`index + 1 < items.length`). Relating the computed value back to `index` requires proof that the offset is exact,
	- equal lengths for the collections created from the same length: a copy, or `map` over a collection.
4. **Loops** are analysed until the facts stop changing. A bound that keeps growing from one iteration to the next becomes unknown. A counter starting at zero and increasing by one stays non-negative only if the increments cannot wrap.
5. **Mutations drop facts.** An assignment replaces the facts of a place with those of the new value; any other mutation of a place drops its facts. A mutation that may change the length of a collection drops the facts about its length.

The [contract rules](/functions/contracts#what-the-compiler-proves) extend these facts with integer comparisons, exact offsets and facts transferred through signatures. A call uses the ranges, effects and guarantees in the signature. Only a declared [predicate](/functions/contracts#predicates) exposes its defining condition. The caller never analyzes an ordinary function body.

What the rules prove impossible is a compile error: an index proven out of bounds, a divisor proven to be zero, a conversion proven to fail, a certain overflow. The [JavaScript bound](#compatibility-with-javascript) of `Integer` also applies to the proof of exact arithmetic.

```fa
let scores = [10, 20, 30]

for index in 0..scores.length {
	console.log(scores[index]) -- proven by the loop
}

function at = (items: Array<Integer>, index: Integer): Integer? => {
	if index >= 0 and index < items.length {
		return items[index] -- proven by the guard
	}
	none
}
```

### Overflow

The compiler tracks the range of every result. A certain overflow is a compile error, an impossible one generates no check, and a possible one is checked at runtime in development: the program [stops](/values/errors#stops) instead of producing a wrong result.

An arithmetic expression is computed exactly: only its final result is checked against the type it goes to. The intermediate results only have to fit in an `Int64` (an `Int128` when an operand is an `Int128` or a `UInt64`), so `let average: Int8 = (a + b) // 2` never stops, even though `a + b` may not fit in an `Int8`.

```fa
let a: Int8 = readInt8()
let b: Int8 = readInt8()

let c: Int16 = a + b -- no check: `a + b` is between -256 and 254
let d: Int8 = a + b  -- checked at runtime: stops the program if the result doesn't fit
let e: Int8 = 100 + 100 -- compiler error: 200 doesn't fit in an Int8
let f: Int8 = c -- compiler error: `c` may not fit. Narrow it, or convert it with `Int8(c)`
```

Only arithmetic (including a compound assignment, a prefix `-` and `abs()`) is checked at runtime. Any other value, like a name, a field or a call, must be proven to fit its type, or be converted.

When the result may genuinely overflow, choose the behavior you want explicitly:

```fa
let wrapped = a.wrappingAdd(b) -- wraps around
let saturated = a.saturatingAdd(b) -- clamps to the bounds of the type
let checked = a.checkedAdd(b) catch error => 0 -- throws ArithmeticError on overflow
```

The same variants exist for `Sub`, `Mul` and `Pow` (`wrappingSub`, `saturatingMul`, `checkedPow`, ...). See [arithmetic](/operations/arithmetic#overflow).

In development (`fa run`, `fa test`, `fa develop`), possible overflows are checked and stop the program. A release build (`fa build`) doesn't check them by default, like Rust's release profile: an overflow then wraps around on native targets and loses precision beyond 2^53 on JavaScript. The checks are cheap, since the compiler only keeps the ones it can't prove away, but they prevent some optimizations in the tightest loops. The build option `overflowChecks` changes the default (`overflowChecks = true` keeps the checks in a release build), and so does `--overflow-checks=true|false` on the command line. Certain overflows are always compile errors, and divisions by zero, indexes and conversions are always checked. See [configuration](/architecture/configuration#build).

### Compatibility with JavaScript

On JavaScript targets, an `Integer` is a JavaScript number, which is exact up to 2^53 − 1. When enabled, its overflow checks use these bounds and [stop](/values/errors#stops) the program before precision is lost. A certain overflow of these bounds (`let big: Integer = 2 ** 60`) is a compile error on JavaScript. An [exactness proof](/functions/contracts#integer-offsets) must also use the target bounds.

The `wrapping` and `saturating` variants on an `Integer` compute with 64 bits on JavaScript too, then check the result against 2^53 − 1, so they may stop. For hashing code that runs on JavaScript, use `UInt32`, `Int32` or an explicit `Int64`.

`Integer.jsMaxSafeInteger` is 2^53 − 1. If you want the same behavior on every target, use a ranged integer:

```fa
type JsInteger = Integer where self is in -Integer.jsMaxSafeInteger..=Integer.jsMaxSafeInteger
```

The 64-bit and wider types written explicitly (`Int64`, `UInt64`, `Int128`, `UInt128`) and `BigInt` are exact on JavaScript too, but slower: they compile to JavaScript `BigInt` values.

## Floats

`Float` is an alias for `Float64`. The available float types are:

- `Float32`: 32-bit floating-point number,
- `Float64`: 64-bit floating-point number.

```fa
let pi: Float = 3.14159
let small: Float32 = 0.5
```

A literal containing a `.` or an exponent is inferred as `Float`.

A `Float32` is accepted where a `Float` is expected, since the conversion is exact. But arithmetic, comparisons and equality never mix the two: a `Float32` is rounded after every operation, so the mix has to be visible. Write `Float(x)` or `Float32(x)`:

```fa
let single: Float32 = 0.1
let pi: Float = 3.14159
let double: Float = single -- valid: exact
let sum = single + 1.5 -- a Float32: the literal adapts
let mixed = single + pi -- error: cannot add `Float32` and `Float`. Use `Float(single) + pi`.
let back = Float32(pi) -- rounds to the nearest Float32: never fails
```

Floats follow the IEEE 754 standard, on every target:

- `/` on floats never fails: dividing by zero gives an infinity, or NaN for `0.0 / 0.0`. Overflowing gives an infinity. Floats don't stop the program and don't throw.
- `NaN == NaN` is `false`, and every ordering comparison with NaN is `false`. `-0.0 == 0.0` is `true`. Test NaN with `value.isNaN()`, and infinities with `value.isFinite()`.
- As a `Set` element or a `Map` key, floats are compared with the *SameValueZero* rule, like in a JavaScript `Map`: NaN finds NaN, and `-0.0` and `0.0` are the same key.

## Constants

Every integer type has a `minValue` and a `maxValue`: `Int8.minValue` is `-128`, `UInt64.maxValue` is 2^64 − 1. The float constants are `Float.maxValue`, `Float.infinity`, `Float.nan` and `Float.epsilon`. `Integer.jsMaxSafeInteger` is 2^53 − 1 (see [compatibility with JavaScript](#compatibility-with-javascript)).

## Printing numbers

Interpolation, `toString()` and `console.log` print numbers the same way on every target, the way JavaScript does:

- integers and big integers in decimal: `-128`, `12` (no `n`),
- floats in the shortest form that reads back as the same value, without a trailing `.0`: `2`, `0.5`, `0.30000000000000004`, `1e+21`, `NaN`, `Infinity`. A `Float32` prints the shortest form that reads back as the same `Float32`: `0.1`, not `0.10000000149011612`,
- percentages as their value out of 100, rounded to 15 significant digits: `50%`, `12.5%`, `10%`.

## Big integers

Big integers are integers with an arbitrary large size. They are defined with the `BigInt` type or the `n` suffix.

```fa
let myBigInteger = 12n
let myTypedBigInteger: BigInt = 12
let myConvertedBigInteger = BigInt(12)
```

A big integer never overflows. Its `//` and `%%` throw `DivisionByZero` like the integer ones, and its `**` needs an exponent that is not negative.

Big integers are never mixed with other integers: convert with `BigInt(value)`, or with `Integer(big)`, which `throws ArithmeticError` unless the value is proven to fit. There is no `BigInt` of a float: round it first with `Integer.round`.

## Percentages

A `Percentage` is a number that represents a fraction of 100. Percentages are mostly used to distinguish relative values from absolute values.

:::tip
In user interface layouts, `50` pixels and `50%` of the parent are different things. Giving percentages their own type makes it impossible to mix them up.
:::

A percentage is written with the `%` suffix after a number literal:

```fa
let half = 50%
let typedHalf: Percentage = 50%
```

The `%` suffix can also be applied to an expression in parentheses:

```fa
let width = 30
let margin = 10

let total = (width + margin)% -- 40%
```

The suffix only applies to a number literal or to a parenthesized expression. To turn a value stored in a name into a percentage, wrap it in parentheses:

```fa
let fifty = 50

let a = fifty% -- error: `%` only applies to a literal or a parenthesized expression
let b = (fifty)% -- 50%
```

`Percentage(value)` creates a percentage from a value as well, but the `(value)%` syntax is preferred: the formatter rewrites `Percentage(width + margin)` into `(width + margin)%`.

:::note
This is a deliberate exception to the "one way to write things" rule, to keep user interface code readable.
:::

:::caution
`%` is **not** the remainder operator: it only builds percentages. The remainder operator is `%%`. See [arithmetic](/operations/arithmetic).
:::

A percentage is stored as the fraction it represents, in a 64-bit float: `50%` is stored as `0.5`, and `(value)%` divides an integer or a float by 100 (not a big integer nor a percentage). A percentage has its own type, and it is not implicitly converted to other number types:

```fa
let percentage = 50%

let ratio: Float = percentage -- error: a `Percentage` is not a `Float`
let converted = Float(percentage) -- 0.5
```

Operations between percentages and other numbers are explicitly defined (see [result types](#result-types)):

```fa
let size = 40.0 * 50% -- Float * Percentage => Float: 20.0
let total = 20% + 30% -- Percentage + Percentage => Percentage: 50%
let ratio = Float(50%) -- explicit conversion: 0.5
```

## Result types

The type of each arithmetic operation, by kind of operands. Both operands must be of the same kind; a literal operand adapts to the other one.

| Operands | `+` `-` `*` | `/` | `//` | `%%` | `**` |
| --- | --- | --- | --- | --- | --- |
| integers | integer, by [range](#ranges-through-arithmetic) | `Float` (both operands converted to `Float` first) | integer | integer | integer |
| `Float32` | `Float32` | `Float32` | `Float32` | `Float32` | `Float32` |
| `Float64` | `Float64` | `Float64` | `Float64` | `Float64` | `Float64` |
| `BigInt` | `BigInt` | `Float` | `BigInt` | `BigInt` | `BigInt` |

- On floats, `//` is the floor of the quotient, as a float (`7.5 // 2.0` is `3.0`), and `%%` is the matching remainder.
- An integer `//` or `%%` whose divisor isn't proven non-zero `throws DivisionByZero`. See [division by zero](/operations/arithmetic#division-by-zero).
- An integer or big integer `**` whose exponent isn't proven to be non-negative `throws ArithmeticError`.
- The prefix `-` keeps the type of its operand. On integers it is arithmetic: `-x` with `x: UInt8` is checked at runtime when it goes to a `UInt8`, and is a compile error when it can't fit.
- `Float32` and `Float64` operands don't mix: convert one of them (see [floats](#floats)).

With percentages:

| Operation | Result |
| --- | --- |
| `Percentage + Percentage`, `Percentage - Percentage` | `Percentage` (`20% + 30%` is `50%`) |
| `Percentage * Percentage` | `Percentage` (`50% * 50%` is `25%`) |
| `Percentage / Percentage` | `Float` (`50% / 25%` is `2.0`) |
| `Float * Percentage`, `Percentage * Float` | the float type (`40.0 * 50%` is `20.0`) |
| `-percentage` | `Percentage` |

Any other mix, like `Integer * Percentage`, is an error: convert first (`Float(count) * 50%`). A literal without `%` doesn't adapt to a percentage: `50% * 2` is an error, write `50% * 2.0` (a `Float`, `1.0`) or `50% * 200%` (a `Percentage`). Percentages are ordered with `<`, `<=`, `>` and `>=`, and compared with `==`, only between themselves.

## Conversions

Fa never converts a number from one kind to another implicitly. Mixing kinds in an operation is a compile error:

```fa
let count: Integer = 3
let ratio: Float = 0.5

let result = count * ratio -- error: cannot multiply `Integer` by `Float`. Use `Float(count) * ratio`.
let converted = Float(count) * ratio -- 1.5
```

The conversions between numbers:

| Conversion | Result |
| --- | --- |
| `Float(integer)`, `Float32(...)` | the nearest float: never fails |
| `Float(percentage)` | the fraction: `Float(50%)` is `0.5` |
| `BigInt(integer)` | exact: never fails |
| `Int8(integer)`, `Integer(bigInt)`, ... | exact; `throws ArithmeticError` when the value isn't proven to fit |
| `Percentage(number)` | the number divided by 100 (prefer `(number)%`) |
| `Integer.round(float)`, `Integer.floor`, `Integer.ceil`, `Integer.truncate` | the rounded integer (halves away from zero); `throws ArithmeticError` when the float is NaN, infinite or out of range, unless its value is known (a literal, or a value declared with a literal) |

Converting a float to an integer requires choosing how to round it:

```fa
let rounded = Integer.round(2.7) -- 3
let floored = Integer.floor(2.7) -- 2
```

See [arithmetic](/operations/arithmetic) for the available operations and [type conversion](/types/type-conversion) for conversions between types.

:::implementation
## Implementation details

### Level 1

[Integer bounds](../../design/checker.md#51-sized-and-ranged-integers) depend on the target. An ordinary JavaScript `Integer` has the safe signed range through 2^53 − 1. The native target uses signed 64-bit bounds in the checker and interpreter. An explicit fixed-width type always retains its width. The checker carries bounds and constants in a signed 256-bit representation so both extremes of `UInt128` can participate in a proof.

The [IR](../../design/intermediate-representation.md) records the selected arithmetic policy. The interpreter keeps exact wide operands and uses arbitrary precision for `BigInt`. JavaScript uses numbers for ordinary integers and fixed-width types through 32 bits, and `BigInt` for explicitly wide integers and arbitrary precision. Guarded conversions still check their range in a release build.

Every engine rounds `Float32` results to binary32. A percentage stores a binary64 fraction and has its own display rule. See the [integer](../../conformance/level-1/integers/), [floating-point](../../conformance/level-1/floats/), [percentage](../../conformance/level-1/percentages/) and [parsing](../../conformance/level-1/parsing/) programs.

### Native target

An integer is stored in the [narrowest machine integer](../../design/native-code.md#3-layouts) that holds its range, so a sized type has its declared width. A [checked operation](../../design/native-code.md#6-stops-and-limits) uses the overflow flag of the processor when the range is a whole machine type, and otherwise computes in a wider integer before it compares. A conversion from a float tests the value before the cast. A `BigInt` is an immutable block of digits that its copies share.
:::
