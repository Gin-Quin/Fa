# Ranges

A range describes a span of consecutive integers. Ranges are values of the type `Range`, and can be mutable or immutable.

```fa
let myRange = 1..3
let myTypedRange: Range = 1..3

mutable myMutableRange = 1..3

myMutableRange.start = 2
myMutableRange.end = 4
```

A `Range` is an object with three fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `start` | `Integer?` | the first integer, `none` when there is no lower bound |
| `end` | `Integer?` | the upper bound, `none` when there is no upper bound |
| `includesEnd` | `Boolean` | `true` for `..=`, `false` for `..` |

`1..3` is `Range { start = 1, end = 3, includesEnd = false }`. The bounds are integers of any integer type whose range fits in an `Integer` (a `UInt64` bound needs a proof or a conversion): they are [ranges of `Integer`](/values/numbers#integer-types-are-ranges). There are no ranges of floats, characters or strings.

## Exclusive and inclusive bounds

Like in Rust, `..` **excludes** the upper bound, and `..=` **includes** it.

```fa
0..3  -- 0, 1, 2
0..=3 -- 0, 1, 2, 3
```

This rule holds everywhere a range appears: iteration, slicing, and pattern matching.

```fa
let data = [10, 20, 30, 40, 50]

data[1..3]  -- [20, 30]
data[1..=3] -- [20, 30, 40]
```

:::tip
`..` is the form to reach for by default. `array[0..array.length]` covers the whole array, and `a..b` always contains `b - a` items.
:::

## Unbounded ranges

You can leave either bound out:

```fa
let fromOne = 1..         -- 1 and upwards
let belowTen = ..10       -- everything below 10
let upToTen = ..=10       -- everything up to and including 10
let everything = ..       -- everything
```

Unbounded ranges are useful for slicing, where a missing bound is taken from the collection:

```fa
let data = [10, 20, 30, 40, 50]

data[2..]  -- [30, 40, 50]
data[..2]  -- [10, 20]
data[..]   -- a copy of the whole array
```

## Iterating over a range

```fa
for i in 0..10 {
	console.log(i) -- 0 to 9
}

for i in 1..=10 {
	console.log(i) -- 1 to 10
}
```

When you do not need the current number, leave the binding out:

```fa
for 1..=3 {
	console.log("hello") -- printed three times
}
```

The loop variable is an `Integer`, known to be between the bounds of the range (see [range analysis](/values/numbers#range-analysis)): in `for i in 0..10`, `i` is between 0 and 9.

A range whose end is not after its start is **empty**: `5..2` and `3..3` contain nothing, and iterating over them runs the body zero times. Ranges only count upwards, one by one: to count down, or by steps of two, compute the value from the loop variable (`for i in 0..count { let down = count - 1 - i }`).

A range can only be iterated if it has a lower bound. A range without an upper bound is an infinite loop, which you leave with `break` (if the loop variable would go past the maximum `Integer`, the program [stops](/values/errors#stops)):

```fa
for i in 1.. {
	if i > 100 {
		break
	}
}

for i in ..10 { -- error: this range has no start
}
```

## Slicing with a range

Indexing a collection or a string with a range copies the selected items into a new value:

```fa
let subarray = numbers[6..9] -- copies the elements at indices 6, 7 and 8 into a new array
let substring = text[0..5]   -- copies the first five UTF-16 code units into a new string
```

These slice rules are shared by strings, arrays and `Bytes`. Negative endpoints are normalized by adding the length. The start and an exclusive end must be within `0..=length` after normalization. An inclusive end must designate an existing item, within `0..length`: `"ab"[0..=2]` is rejected; use `"ab"[0..2]` instead. A certain invalid bound is a compile error, including an inclusive end equal to length. Otherwise it is checked at runtime.

A start equal to length is valid and gives an empty slice. Reversed normalized bounds give an empty slice, and `[..]` of an empty value succeeds. When the compiler cannot prove that the range is in bounds, the slice `throws IndexError`, which you must propagate with `try` or handle with `catch`:

```fa
let data = [1, 2, 3]

let a = data[0..2]                 -- provably in bounds: no error possible
let b = try data[0..count]         -- `count` is unknown: throws IndexError
let c = data[0..count] catch error => []
```

See [smart bound checks](/collections/arrays#smart-bound-checks) and [errors](/values/errors).

## Matching a range

Test whether a range contains an integer with `is in`, and use `is not in` for the opposite. The operators are the same for a range written in place and for a [stored one](#ranges-as-values):

```fa
if age is in 18.. {
	console.log("Adult")
}

if score is not in 0..=100 {
	console.log("Invalid score")
}

let passing = 60..=100

if score is in passing {
	console.log("passed")
}
```

In the branches of a `when`, a range is a pattern written alone:

```fa
let label = when score is {
	0..60 => "fail"
	60..80 => "pass"
	80..=100 => "excellent"
	else => "out of range"
}
```

Like an `is` check, matching a range written in place narrows the type of the value: inside the `0..60` branch, `score` is an `Integer where self is in 0..=59`. See [numbers](/values/numbers#limiting-the-values-of-an-integer) and [conditionals](/control-flow/conditionals).

Alternatives can hold ranges beside literals, types and `none`. The operator is written once, for the whole group:

```fa
if byte is in 45 | 48..=57 {
	console.log("a sign or a digit")
}

if byte is not in (45 | 48..=57) {
	console.log("neither")
}
```

A range written in place only matches integers: compare floats with `<` and `>=`. Its bounds can be any integer expressions; the narrowing uses what the compiler knows about them. The value is evaluated once, before the bounds, and a bound that can't change the answer isn't evaluated.

Without `in`, `score is 0..60` is an error, which `fa format` corrects. A stored range is a value and not a pattern: it can't be an alternative or a branch of a `when`.

## Ranges as values

A range is an ordinary value: it can be stored, passed to a function and returned.

```fa
function middleThird = (length: Integer): Range => (length // 3)..(2 * length // 3)

let data = [1, 2, 3, 4, 5, 6, 7, 8, 9]
let middle = data[middleThird(data.length)] catch error => [] -- [4, 5, 6]
```

:::implementation
## Implementation details

A [stored range](../../packages/lowering/tests/programs/range_values.ir) is a record with optional start and end values and the Boolean `includesEnd`. Equality compares the fields and a copy has independent bounds. Membership and slicing read the saved bounds once. A loop over a range requires a start. An inclusive loop exits at its final value before trying to increment it.

The [range programs](../../conformance/level-1/ranges/) cover open endpoints, bounds, conversion to a stored value and iteration. Native code stores this record inline.
:::
