# Type operations

Types can be combined with operators. Every operator below works at compile time and produces a new type.

## Spread

Use `...` to include an object's public data fields in another object type. A spread goes where the fields would go. Each field keeps its type, default and `readonly` setting. Methods and `#private` fields stay with the original type.

```fa
type Request = { readonly path: String }
type Timestamp = { timestamp: Integer }
type Auth = { token: String }

type AuthenticatedRequest = {
	...Request
	...Timestamp
	...Auth
	retries: Integer = 0
}

let request = AuthenticatedRequest { path = "/", timestamp = 3, token = "key" }
console.log(request.retries) -- 0
```

Fields keep their written order, including the fields from each spread. This order matters when printing the type or turning it into a [schema](/types/types-at-runtime#typetoschematype-schema).

A repeated field with the same type appears once. A different type for the same field is an error, even if you wrote the field yourself. A [value spread](/values/objects) allows a later field to replace the copied value. To resolve a conflict between types, use the `Pick` and `Omit` [type functions](/types/type-functions) to select the fields to include.

```fa
type TypeA = { foo: String, bar: Integer }

type TypeB = {
	...Pick<TypeA, { foo }>
	someNumber: Integer
}
-- TypeB is { foo: String, someNumber: Integer }

type TypeC = {
	...Omit<TypeA, { foo }>
	baz: Boolean
}
-- TypeC is { bar: Integer, baz: Boolean }
```

Only object types can be spread. A [type function](/types/type-functions) can spread a type parameter, as in `type Tagged<Entity> = { ...Entity, tag: String }`. The compiler checks for conflicts when you supply `Entity`. Spread is the only way to compose object types. Fa has no intersection operator.

## Union

The `|` operator accepts a value of **either** side. The alternatives must be [distinguishable at runtime](/types/unions#members-must-be-distinguishable). Use `is` to test which alternative you have.

```fa
type Item = { foo: String, bar: Integer } | { foo: Integer, baz: String }
type Greeting = "hello" | "world"

function greet = (value: Greeting) => {
	if value is "hello" {
		console.log("hello")
	} else {
		console.log("world")
	}
}
greet("world")
```

See [unions](/types/unions).

## Difference

The `-` operator removes alternatives from a type. Each member on the left that satisfies the type on the right disappears. A union on the right removes each of its members. Subtractions in a chain run from left to right.

```fa
type Words = "hello" | "world" | "you" | "fine?"
type Removed = "hello" | "you"
type Rest = Words - Removed -- "world" | "fine?"

let word: Rest = "world"
```

A [named union](/types/unions#named-unions) or an [enumeration](/types/enumerations) keeps its identity. Here a `Round` is a `Shape`. A match on `Round` needs only the `Circle` branch.

```fa
type Shape = Union { Circle = { radius: Float }, Point }
type Round = Shape - Shape.Point

function radius = (shape: Round): Float => when shape is {
	Shape.Circle as circle => circle.radius
}

let circle: Round = Shape.Circle { radius = 2.0 }
let shape: Shape = circle
console.log(shape, radius(circle))
```

Subtracting integers keeps the remaining ranges, including both sides of a gap. Removing the last alternative gives `Never`.

```fa
type Digit = Integer where self is in 0..=9
type Nonzero = Digit - 0 -- 1 through 9
type Ends = Nonzero - (Integer where self is in 3..=7) -- 1, 2, 8 or 9
type Empty = Ends - Ends -- Never
type Yes = Boolean - false -- true
```

Removing a member that is absent is an error (`TY111`), even if other members on the right are present. For example, `Digit - 10` would remove nothing. Other types cannot be split (`TY110`). Fa has no type for every string except `"hello"`, so `String - "hello"` is an error. To remove fields from an object type, use `Omit`.

## Optional

The suffix `?` adds `None` to a type.

```fa
type MaybeInteger = Integer?
-- the same as Optional<Integer>, and as Integer | None
```

Adding `None` twice has no effect, so `Integer??` is the same as `Integer?`.

See [optionals](/values/optionals).

## Special types

| Type | Meaning |
| --- | --- |
| `Never` | no value at all |
| `None` | exactly one value, `none` |
| `Error` | any error |
| `Void` | the result of a function that returns nothing |

Fa has no type that accepts every value. Use a [generic parameter](/types/generics) or a [union](/types/unions) to describe the values you expect.

`Never` is the type of an expression that never produces a value. This includes `throw`, `return`, `break` and `continue`, a `loop` without `break`, and calls to functions that return `Never`. An expression of this type fits anywhere. In a union, `Never` disappears. For example, `if ready { 1 } else { throw error }` has type `Integer`.

```fa
function runForever = (): Never => {
	loop {
		console.log("still running")
	}
}
```

`Void` has a single, empty result, distinct from `none`. A function declaration that returns nothing can omit its result type. A function type spells it `Void`. A generic parameter can also receive `Void`, as in `Writer<Void>` below or `Task<Void>` once tasks are available.

```fa
type Writer<Output = Void> = (text: String) => Output
function write = (text: String) => console.log(text)

let sink: Writer<Void> = write
sink("ready")
```

A `Void` result cannot be stored, combined in a union or made optional. The compiler rejects `let result = write("done")` and `items.map(write)`, which would produce an `Array<Void>`. Use a `for` loop for a call on each item. See [defining functions](/functions/defining-functions).

Every member of an [`Errors`](/values/errors) type satisfies `Error`.

## Precedence

The operators bind in this order, from tightest to loosest.

1. `?` (optional suffix)
2. `-` (difference)
3. `|` (union)

`...` only appears as a member of an object type. Use parentheses to make the order clear.

```fa
type A = (String | Integer)? -- optional of a union
type B = String | Integer? -- the same type as A
type C = ("hello" | "world") - "world" -- "hello"
type D = "hello" | "world" - "world" -- "hello" | Never
```

:::implementation
## Implementation details

The [object checker](../../packages/checker/src/objects.rs) combines field declarations before checking the literal. [Spread examples](../../conformance/level-2/methods/type-spreads.fa) cover repeated fields, defaults, private data and methods.

The [difference checker](../../packages/checker/src/type_difference.rs) keeps the original tags of a named union and the declaration of an enumeration. Integer alternatives retain their storage kind as the checker cuts [intervals](../../packages/checker/src/integer_set.rs). The result uses the same types as a written union. Lowering needs no subtraction at runtime.

The [difference programs](../../conformance/level-2/type-difference/) exercise split ranges, exhaustiveness, generic substitution and empty results. [Checker cases](../../packages/checker/tests/cases/type-difference/) cover invalid removals and assignments. [Generic results](../../conformance/level-2/generics/void-results.fa) cover `Void` in function types.
:::
