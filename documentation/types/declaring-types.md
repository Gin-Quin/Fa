# Declaring types

Types exist at compile time. You can name them, pass them to [generic](/types/generics) declarations and compute them with [type functions](/types/type-functions).

Use `type` to declare a type. In an object type, each field name is followed by `:` and the type of the field.

```fa
type MyType = {
	foo: String
}
```

A type is always immutable. The compiler rejects this declaration.

```fa
mutable type MyType = { -- error: a type cannot be mutable
	foo: String
}
```

## What a type is

A type is a **constraint on values**. `Integer` accepts signed 64-bit integers within the [target's bounds](/values/numbers#compatibility-with-javascript). `Integer<min = 0>` also requires a nonnegative value.

Writing `value: Type` means that `value` **satisfies** `Type`. A **literal type** accepts a single value. You can use string, integer, Boolean and floating-point literals as types.

```fa
type Greeting = "hello"
type Answer = 42
type Ready = true
type Half = 0.5

let greeting: Greeting = "hello"
let answer: Answer = 42
function start = (ready: Ready, step: Half) => console.log(ready, step)
start(true, 0.5)
```

`"goodbye"` fails the `Greeting` constraint. Similarly, `start(false, 0.5)` fails because the first parameter requires `true`.

A floating-point literal type uses the finite `Float` value of the literal after rounding. Both signs of zero denote the same type. A value keeps its sign, so dividing `1.0` by `-0.0` still produces negative infinity.

Use a [union](/types/unions) to accept several literals.

```fa
type Direction = "north" | "south" | "east" | "west"
type Step = -0.5 | 0.5
```

## Inferred types and known values

Without an annotation, a literal gives a binding its **base type**.

```fa
let answer = 42 -- Integer
let status = "ready" -- String
let ready = true -- Boolean
let step = 0.5 -- Float
let numbers = [1, 2] -- Array<Integer>
```

[`Type<answer>`](/types/type-functions#typevalue) and [generic inference](/types/generics#inference) use the binding's type. An annotation supplies that type explicitly. A [static](/advanced/metaprogramming#static-values) value keeps its literal type. Static declarations are planned for a later level.

The compiler also tracks **facts** about a value, including its exact literal, its integer range and the member of a union it holds. Facts can justify an assignment, prove an index is valid, make a `when` exhaustive and keep references precise.

```fa
let five = 5
let small: Integer<min = 0, max = 10> = five

let known = 0.5
let half: 0.5 = known
console.log(small, half)
```

Changing a value invalidates facts about its old contents. If you declare `mutable count = 5` and then add an unknown integer, the compiler can no longer prove that `count` lies between 0 and 10.

Without an expected type, an `if` or `when` joins the base types of its branches. A mix of `Integer` and `Float` literals is ambiguous. Use `1.0` for a floating-point branch or supply the expected type as in `ratio`.

```fa
function describe = (ready: Boolean) => {
	let label = if ready { "yes" } else { 0 } -- String | Integer
	let ratio: Float = if ready { 1 } else { 0.5 }
	console.log(label, ratio)
}
describe(false)
```

See [numbers](/values/numbers) for how ranges are computed and [narrowing](/control-flow/conditionals#narrowing) for tests that add facts.

## Type constructors

Fa provides five built-in type constructors. Four build types out of members. The fifth, `CStruct`, specifies a C memory layout and is planned with foreign code support. Use them with `type`.

| Constructor | Use for | Page |
| --- | --- | --- |
| `Enum` | one value out of a named set | [enumerations](/types/enumerations) |
| `Fields` | any combination of a named set | [fields](/types/fields) |
| `Union` | one of several differently-shaped values | [unions](/types/unions) |
| `Errors` | a union whose members are errors | [errors](/values/errors) |
| `CStruct` | an object with the memory layout of C, shared with C code or a GPU | [foreign code](/advanced/foreign-code#cstruct) |

```fa
type Color = Enum { red, green, blue }

type Permissions = Fields { read, write, admin }

type Shape = Union {
	Circle = { radius: Float }
	Rectangle = { width: Float, height: Float }
}

type ApiError = Errors {
	Timeout = { after: Integer }
	Network = { message: String }
}
```

A member of a `Union` or an `Errors` type written without `=` carries no data, like `Cancelled` in `Errors { Timeout = { after: Integer }, Cancelled }`.

## Anonymous types

An annotation can use an inline object or function type.

```fa
function move = (point: { x: Integer, y: Integer }) => console.log(point)
function onMessage = (handler: (message: String) => Void) => handler("ready")

move({ x = 1, y = 2 })
onMessage((message) => console.log(message))
```

In a function type, `Void` is the return type of a function that returns nothing. See [special types](/types/operations#special-types).

## Type aliases

An alias gives an existing type another name. `UserId` and `Integer` are the same type.

```fa
type UserId = Integer
type Handler = (request: String) => String

let userId: UserId = 12
let count: Integer = userId
```

Fa uses [structural typing](/advanced/structural-typing). Object types with the same public data fields and types are structurally compatible. Methods and defaults do not affect that comparison. A type can also have private state. Only its own methods may name a `#private` field or method. A public view can read the public data. A plain object with just those public fields cannot supply the private state.

```fa
type Counter = {
	label: String
	#count: Integer = 0
	function create = (n: Integer): Self => Self { label = "count", #count = n }
	function current = (self) => self.#count
}

type Count = Counter
let make = Count.create
let read = Count.current
let counter = make(7)
console.log(counter.label, read(counter), counter.current())
```

An alias retains the original methods. Through a type, `Count.current` is a function value whose first parameter is the receiver. Through an instance, call the method as `counter.current()`. To save a call on this particular instance, use `() => counter.current()`.

Printing, equality and spreads use public data. A whole value keeps its private state when copied. Inferred unions preserve [written alternatives](/types/unions#written-alternatives-with-identical-fields) with different methods or destructors and dispatch to the actual alternative. See [what is compared](/advanced/structural-typing#what-is-compared).

To distinguish two types with the same data, give each its own field name or wrap the value in a single-member union.

```fa
type UserId = { user: Integer }
type ProductId = { product: Integer }

type OrderId = Union { Order = Integer }

let orderId = OrderId.Order(12)
```

## Generic types

Write generic parameters between angle brackets after the type name. A capitalized parameter receives a type.

```fa
type Point<NumberType> = {
	x: NumberType
	y: NumberType
}

type Pair<Left, Right> = {
	left: Left
	right: Right
}

type Coordinate = Pair<Float, Float>
```

Supplying parameters to a generic type produces a type, so a generic type is a [type function](/types/type-functions). In an annotation, write all parameters except those with defaults. For example, `Point<Integer>` needs its argument because `NumberType` has no default. Parameters can have constraints or receive compile-time values. See [generics](/types/generics).

## Creating values of a type

When the context supplies the type, an object literal is enough. Otherwise write the type before the literal. If the fields determine the generic parameters, you can leave the arguments out of the constructor.

```fa
type Point<NumberType> = { x: NumberType, y: NumberType }

let point: Point<Integer> = { x = 12, y = 13 }
let explicit = Point<Integer> { x = 12, y = 13 }
let inferred = Point { x = 12, y = 13 } -- Point<Integer>
let floatPoint = Point<Float> { x = 12, y = 13 }
```

With `Point { x = 12, y = 1.5 }` the fields suggest different types for `NumberType`, so inference fails. Writing `Point<Float>` gives both literals a floating-point context.

Object literals use braces. Both `Point(12, 13)` and `Point(x = 12, y = 13)` are errors. A [named union member](/types/unions#named-unions) with a separately typed payload takes the value in parentheses, as in `OrderId.Order(12)`.

Writing the type twice, as in `let point: Point<Integer> = Point<Integer> { ... }`, produces a warning. The formatter keeps the plain literal. A [union member](/types/unions#named-unions) always needs its name, as in `let circle: Shape.Circle = Shape.Circle { ... }`. Collections follow the same rule with [list literals](/collections/arrays#creating-collections).

### Types inside a type

Inside a type, refer to a nested type by its name or through `Self`. Outside, qualify the name with its owner.

```fa
type Palette = {
	type Color = Enum { red, green, blue }
	color: Color = Self.Color.blue
	function current = (self): Self.Color => self.color
}

let palette = Palette { color = Palette.Color.green }
console.log(palette.current(), Palette.Color.members)
```

Nested names work in annotations, literals, members, patterns, static functions and enumeration `members`, including through another file (`library.Palette.Color`). A nested type may be called `Error`, as in `Farm.Error`. A bare `Error` still names the prelude's type. Values print with the nested type's own name, for example `Error.Failed`.

## Naming

By convention, types are written in `PascalCase` and values in `camelCase`.

Capitalization matters only in a [generic parameter list](/types/generics#type-parameters-and-compile-time-value-parameters). A capitalized parameter receives a type and a lowercase parameter receives a compile-time value. Everywhere else it is a convention. For example, `type main = { foo: String }` declares a type because it starts with `type`.

:::implementation
## Implementation details

The [checker](../../packages/checker/src/check.rs) resolves literal types when reading a type expression. [Checked types](../../packages/checker/src/checked.rs) represent a Boolean singleton by its truth value and a floating-point singleton by its binary64 bits, with a single representation for zero. [Literal programs](../../conformance/level-2/literal-types/) cover typed arguments, narrowing, signed zero and discriminants.

[Object declarations](../../packages/checker/src/objects.rs) record the owner used for nested names and access checks. [Method programs](../../conformance/level-2/methods/) cover aliases, private fields, method values and dispatch on written alternatives.
:::
