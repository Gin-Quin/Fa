# Tuples

A **tuple** groups a fixed number of values of possibly different types, addressed by position rather than by name.

The type of a tuple is written `Tuple<...>`, with the type of each element, and a tuple value is written with parentheses:

```fa
let pair = (1, "one")
let typedPair: Tuple<Integer, String> = (1, "one")
```

Like objects, tuples are stored inline and are copied on assignment.

## When to use a tuple

Use a tuple for a short-lived grouping where naming the fields would add noise: most often to return two values from a function, or to hold a key/value pair while iterating over a map.

Use an [object](/values/objects) for anything that is passed around, stored, or has more than three components. Named fields are easier to read than positions.

```fa
-- fine as a tuple
function divide = (a: Integer, b: Integer<min = 1>): Tuple<Integer, Integer> => (a // b, a %% b)

-- better as an object
type Measurement = { value: Float, unit: String }
```

## Accessing elements

Tuple elements are accessed by index, and the index must be a non-negative integer literal (or a compile-time constant) smaller than the number of elements, so that the compiler knows the type of the element:

```fa
let pair = (1, "one")

let number = pair[0] -- Integer
let text = pair[1]   -- String

let index = readIndex()
let unknown = pair[index] -- error: a tuple index must be a literal
let dotted = pair.0       -- error: write `pair[0]`
```

The elements of a `mutable` tuple can be assigned: `pair[0] = 2`.

## Destructuring a tuple

Destructuring unpacks a tuple into named values:

```fa
let pair = (1, "one")

let (number, text) = pair

console.log(number) -- 1
console.log(text)   -- "one"
```

Destructuring works with every declaration keyword:

```fa
mutable (count, label) = pair
use (first, second) = pair
```

It is also the natural way to receive several values from a function:

```fa
let (quotient, remainder) = divide(17, 5) -- 3, 2
```

See [destructuring](/operations/destructuring).

## Tuples in `for` loops

Iterating over a collection of tuples destructures them directly. This is how maps are iterated:

```fa
let usersById: Map<Integer, String> = [(1, "Ana"), (2, "Bao")]

for (id, name) in usersById {
	console.log("{id} -> {name}")
}
```

## Tuples in `when`

A `when` branch can bind the elements of a tuple with `as`:

```fa
when entry is {
	Tuple<Integer, String> as (id, name) => console.log("{id} -> {name}")
	else => console.log("not an entry")
}
```

## Tuples and objects

Tuples and objects are **distinct** types, and there is no implicit conversion between them:

```fa
type Point = { x: Integer, y: Integer }

let tuple: Tuple<Integer, Integer> = (3, 4)
let point: Point = tuple -- error: a tuple is not an object
```

Convert explicitly:

```fa
let (x, y) = tuple
let point: Point = { x = x, y = y }
```

## Comparing tuples

`==` and `!=` compare tuples element by element:

```fa
assert (1, "a") == (1, "a")
assert (1, "a") != (2, "a")
```

Two tuples of different lengths, or with different element types, are different types and cannot be compared. Tuples are not ordered: `<` and `>` don't apply to them.

## No unit tuple

An empty tuple `()` is not a value in Fa, and there is no one-element tuple: `(value)` is a parenthesized expression.

A function that returns nothing has no return type. In a function type, the absence of a return value is written `Void`:

```fa
-- returns nothing: no return type
function log = (message: String) => {
	console.log(message)
}

-- `report` is a function pointer to a function that returns nothing
type Logger = {
	report: (message: String) => Void
}

let logger: Logger = { report = log }
```

`Void` is the unit type of Fa: it can be a type argument, as in `Task<Void>` for a task that returns nothing, but a value can't be declared with it (`let nothing: Void = ...` is an error). `Void` is not `None`: `None` is the type of the `none` value of [optionals](/values/optionals), while `Void` means that there is no value to use.

:::implementation
## Implementation details

A tuple is an ordered [IR record](../../design/intermediate-representation.md#tuples) with numbered fields. The [checker](../../design/checker.md#519-tuples) resolves each constant position before lowering. Reads and writes then use the selected field and its precise type. JavaScript stores the fields in an array. Printing keeps tuple syntax.

The [tuple programs](../../conformance/level-1/tuples/) cover nested access, independent copies, equality and writes. The [destructuring programs](../../conformance/level-2/) and the [ownership programs](../../conformance/level-3/) use them too. Native layout can follow the same rules as an object with the positions in declaration order.
:::
