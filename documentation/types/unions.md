# Unions

A union is a type whose values are one of several alternatives.

## Anonymous unions

The `|` operator builds a union out of existing types.

```fa
type Value = String | Integer
type Direction = "north" | "south" | "east" | "west"
type User = { name: String }
type MaybeUser = User | None -- the same as User?
```

Anonymous unions are structural. `String | Integer` and `Integer | String` are the same type, and a `String` satisfies both.

A union is flattened. Alternatives that another member covers disappear, as does `Never`. For example, `"north" | String` becomes `String`, `0.5 | Float` becomes `Float`, `Int8 | Integer` becomes `Integer` and `Integer? | None` becomes `Integer?`. Together, `true | false` cover every `Boolean`.

This rule applies to literals, ranges, `None`, enumeration and named union members, `Fields` and collections. Object, tuple and function alternatives must remain [distinguishable](#members-must-be-distinguishable), including the written alternatives described below.

### Common fields and methods

A field or method available on every alternative with compatible types can be used without narrowing. Reading a common field gives the union of its possible types. Writing requires the same writable field type on every alternative.

A common method has the same visible parameter names and types on every alternative, apart from the receiver. The result type is the union of the result types. The effects include those of every alternative. The actual alternative supplies the method body and any default arguments.

A common field declared as `Integer` on one alternative and `Int64` on another reads as `Integer | Int64`. The selected alternative determines which type a test sees, even when both hold the number `7`. The same rule applies to the result of a common method.

```fa
type Circle = {
	radius: Float
	function area = (self): Float => self.radius * self.radius * 3.14
}

type Square = {
	side: Float
	function area = (self): Float => self.side * self.side
}

function area = (shape: Circle | Square): Float => shape.area()

console.log(area(Circle { radius = 2.0 }), area(Square { side = 2.0 }))
```

If a member is missing or the signatures differ, narrow first. The diagnostic identifies the missing member or the differing signatures.

### Members must be distinguishable

A union must allow the program to tell which alternative it holds at runtime. There are several ways to do this.

- The alternatives have different runtime kinds, as in `String | Integer`.
- One is an object and the other an `Errors` type. Their fields can be identical.
- The alternatives belong to different named unions, as in `ApiError | StorageError`. Their members can be identical.
- The values are disjoint, as in `"north" | "south"`, `-0.5 | 0.5` or nonoverlapping integer ranges.
- Each object has a required field the other lacks, or a common field has disjoint literal types. Such a field is called a **discriminant**.

```fa
type Size = "small" | "large"
type Shape = { kind: "circle", radius: Float } | { kind: "square", side: Float }
type Reading = { valid: true, data: Float } | { valid: false, data: String }
```

The following groups share a runtime kind.

- Numbers include `Integer`, smaller sized integers and their ranges, `Float`, `Float32`, `Float64`, `Percentage`, enumerations and `Fields` with at most 32 flags.
- Big integers include `BigInt`, explicit `Int64`, `UInt64`, `Int128` and `UInt128`, and `Fields` with more than 32 flags.
- Arrays include `Array`, `GrowingArray`, `InlineArray` and tuples. The planned `OrderedColumnar` also shares this kind.
- Maps share a kind with growing maps. Sets share a separate kind with growing sets.

Strings, Booleans, `none`, functions, bytes, objects and other collections such as the planned `Pool` each have their own kind.

`Integer | Float` is ambiguous because both are numbers. So is `{ name: String } | { name: String, age: Integer }` because the first object has no required field of its own. Use a [named union](#named-unions) for these cases. If a value satisfies several object members at once, copy it into a specific member type before storing it in the union.

### Written alternatives with identical fields

When written object types have the same fields but different methods, a join keeps both alternatives. The selected alternative supplies the method.

```fa
type Person = {
	name: String
	function describe = (self): String => self.name
}

type Greeting = {
	name: String
	function describe = (self): String => "Hello {self.name}"
}

function choose = (p: Person, g: Greeting, flag: Boolean)
	=> if flag { p } else { g }

let person = Person { name = "Ada" }
let greeting = Greeting { name = "Bo" }
console.log(choose(person, greeting, false).describe()) -- Hello Bo
```

Here `choose` returns `Person | Greeting`. Structural assignment still compares data fields. Anonymous shapes without distinct written behavior must still be distinguishable.

This rule also preserves distinct destructors. Destruction follows the exact written owner through generic calls, imports and containers. Copyability depends on every alternative. A possible unique member prevents copying until narrowed. A possible structure requires explicit `copy` unless moved.

## Named unions

Declare a named union with `Union`. Construct an object member by writing its name before the literal.

```fa
type MyUnion = Union {
	Hello = "hello"

	World = "world"

	Car = {
		brand: String
		model: String
		year: Integer
	}

	House = {
		address: String
		price: Integer
	}
}

let myCar = MyUnion.Car {
	brand = "Toyota"
	model = "Corolla"
	year = 2020
}

let myGreeting: MyUnion = "hello"
console.log(myCar.brand, myGreeting)
```

Without an annotation, `myCar` has type `MyUnion` and is known to hold a `MyUnion.Car`. Its fields can be read while this fact holds. A `mutable` binding can receive another member later.

- A literal member such as `Hello = "hello"` accepts that literal directly. No two members of the same union may accept the same literal.
- An inline object member requires the member name and braces.
- A member defined by another type, including a named object type, takes its value in parentheses.
- A member without a definition carries no data.

```fa
type Shape = Union {
	Circle = { radius: Float }
	Labelled = String
	Point
}

let circle = Shape.Circle { radius = 1.0 }
let label = Shape.Labelled("north")
let point = Shape.Point
```

Each named union has its own identity, even when another declaration has identical members. Each member is a type in its own right. `Shape.Circle` is a `Shape` and satisfies `{ radius: Float }`. You can read its fields and pass it to a function expecting that object. A plain `{ radius: Float }` lacks the member's identity.

A member carrying a scalar is distinct from the scalar inside it. A single-member union can use this distinction to give an identifier its own type. Assigning `userId` directly to an `Integer` is an error. Use `as` in a match to reach the payload.

```fa
type UserId = Union { User = Integer }

let userId = UserId.User(12)
let raw = when userId is {
	UserId.User as number => number
}
console.log(raw)
```

Qualify member names through the union, even inside its declaration. For example, a member named `String` does not hide the type `String`. Inside a method, `Self` names the union.

```fa
type Message = Union {
	Text = String
	Empty

	function length = (self): Integer => when self is {
		Self.Text as text => text.length
		Self.Empty => 0
	}
}

let length = Message.length
console.log(length(Message.Text("hello")), Message.Empty.length())
```

The [difference operator](/types/operations#difference) removes named members while preserving the original union's identity. For example, `Shape - Shape.Point` keeps the other members of `Shape`.

A named union can be [generic](/types/generics). Write the member name without arguments when the compiler can infer the parameters as for a typed literal. Otherwise use the applied form, such as `Result<Integer, String>.Ok(1)`.

```fa
type Result<Value, Failure> = Union {
	Ok = Value
	Failed = Failure
}

let result: Result<Integer, String> = Result.Ok(42)
```

## Matching a union

Use `when` to branch on the member. Several alternatives can share a branch.

```fa
type Shape = Union {
	Circle = { radius: Float }
	Rectangle = { width: Float, height: Float }
	Point
}

function classify = (shape: Shape) => when shape is {
	Shape.Circle | Shape.Rectangle => "area"
	Shape.Point => "point"
}

console.log(classify(Shape.Point))
```

### Binding the payload

Use `as` to name the matched value or [destructure](/operations/destructuring) it. In this example `circle` is a `Shape.Circle`. An object pattern can rename fields and collect the remaining fields with `...`. A tuple pattern binds the parts of a tuple payload.

```fa
type Shape = Union {
	Circle = { radius: Float }
	Rectangle = { width: Float, height: Float, label: String }
	Segment = Tuple<Float, Float>
}

function describe = (shape: Shape) => when shape is {
	Shape.Circle as circle => {
		if circle.radius == 0.0 { "point" } else { "circle" }
	}
	Shape.Rectangle as { width as w, height, ...details } => {
		"{details.label} {w}x{height}"
	}
	Shape.Segment as (start, end) => "length {end - start}"
}

console.log(describe(Shape.Segment((1.0, 3.0))))
```

`when` has no guards. To test a condition on the payload, use an `if` inside the branch, as for the circle above. A shared branch can bind fields available on every matched member.

### Exhaustiveness

A `when` must cover every possible member. Missing one is a compile error. Add an `else` branch to handle the rest.

```fa
type Shape = Union { Circle = { radius: Float }, Point }
function describe = (shape: Shape) => when shape is {
	Shape.Circle => "circle"
	else => "something else"
}
```

:::tip
Prefer listing every member over writing `else`. When you later add a member to the union, the compiler will point you at every `when` that needs updating, which is the main reason to use a named union in the first place.
:::

See [conditionals](/control-flow/conditionals) for everything `when` can match.

## Narrowing

Testing a union with `is` narrows it in the branch where the test succeeded. An early return can narrow the remaining code too.

```fa
function describe = (value: String | Integer): String => {
	if value is String {
		return "string of length {value.length}" -- `value` is a String here
	}

	"number {value}" -- `value` is an Integer here
}
```

Comparing a discriminant narrows the entire object. A discriminant can use strings, Booleans or numbers, including floating-point literals.

```fa
type Reading = { valid: true, data: Float } | { valid: false, data: String }
type Measure = { unit: 0.5, data: String } | { unit: 1.5, data: Integer }

function read = (item: Reading): Float => {
	if item.valid == true {
		return item.data
	}
	console.log(item.data)
	0.0
}

function count = (item: Measure): Integer => {
	if item.unit == 0.5 {
		return item.data.length
	}
	item.data
}

console.log(read({ valid = true, data = 3.0 }))
console.log(count({ unit = 0.5, data = "four" }))
```

A runtime test can identify the current member of a union or test a value against a literal or range. If the type and known facts already determine the answer, an always-true type test gives a warning and an impossible one is an error. See [narrowing](/control-flow/conditionals#narrowing).

## Unions and recursion

A type cannot contain itself directly. A declaration such as `type Node = { value: String, child: Node }` would have infinite size and is an error.

Recursion is allowed through a union, including an optional (a union with `None`), and through a collection. The recursive member is then stored on the heap automatically, and each value owns its children.

```fa
type Tree = Union {
	Leaf = { value: String }
	Branch = { left: Tree, right: Tree }
}

type Node = {
	value: String
	child: Node?
}

type Folder = {
	name: String
	folders: Array<Folder>
}
```

Fa allocates the recursive part automatically, without a `Box` type. A recursive value is a [structure](/advanced/memory-management#structures). Moving its last use transfers its children. Keeping two owners requires explicit `copy`. This applies even when every leaf is ordinary data.

Recursive declarations follow these rules.

- A type can only refer to itself through a named `type` declaration. Two declarations can refer to each other.
- Two recursive types are the same type when unfolding them gives the same fields forever. For example, `Node` and another type `Link = { value: String, child: Link? }` are the same type.
- A generic type must refer to itself with its own parameters. For example, `type List<Item> = { head: Item, tail: List<Array<Item>>? }` is an error because every use would need a new type.
- [`DeepKeys`](/types/type-functions#deepkeysobjecttype) stops at a recursive field.

For structures that genuinely need to share nodes, use a collection and [relations](/advanced/relations) instead.

## Unions of errors

An error type is a union whose members are errors. Declare it with `Errors` to use its members with `throws`, `throw` and `catch`.

```fa
type ApiError = Errors {
	Timeout = { after: Integer }
	Network = { message: String }
}

function load = (online: Boolean): String throws ApiError => {
	if not online { throw ApiError.Network { message = "offline" } }
	throw ApiError.Timeout { after = 3 }
}

let result = load(true) catch error => when error is {
	ApiError.Timeout as { after } => "timeout after {after}"
	ApiError.Network as { message } => message
}
console.log(result)
```

See [errors](/values/errors).

:::implementation
## Implementation details

### Level 1

The [checker](../../design/checker.md#520-unions) flattens alternatives and records their positions. A local can narrow to one or more positions after a test. Disjoint integer intervals share a representation where possible. Literal strings use equality. Members of an enumeration retain the identity of their declaration.

[Object alternatives](../../packages/checker/src/object_unions.rs) can differ by required fields or by disjoint literal fields. Construction selects the matching shape before evaluating the fields. A shared field with the same type has one checked path through the eligible tags. When its types differ, a read selects the matching projection and joins the results. Writes must be valid for every possible destination.

The [IR](../../design/intermediate-representation.md#tagged-types) gives nominal members stable tags. Object alternatives use transparent tags where the representation needs to distinguish multiple shapes. An internal tag is never part of the printed object. Literal members also print their data while retaining nominal identity for comparison. An error keeps its qualified name.

The interpreter stores the tag and payload together. JavaScript uses a numeric tag and can put record fields directly beside it. Native code stores a tag of one byte before room for the [largest alternative](../../design/native-code.md#3-layouts). Every engine tests the selected alternative before using its payload. The [anonymous](../../conformance/level-1/unions/) and [named](../../conformance/level-1/named-unions/) programs cover nested stores, comparison, branch bindings and mutation.

### Level 2

The [method checker](../../packages/checker/src/functions/methods.rs) identifies a declaration from the surviving members of a named union. [Common methods](../../conformance/level-2/methods/common.fa) and [written alternatives](../../conformance/level-2/methods/origins.fa) exercise dispatch, default arguments and error propagation. [Integer alternatives](../../conformance/level-2/methods/integer-alternatives.fa) cover distinct storage kinds through a field, a binding pattern and a call. [Literal programs](../../conformance/level-2/literal-types/) cover discriminants. [Pattern programs](../../conformance/level-2/destructuring/) check renamed fields, tuple payloads and remaining fields in shared branches.

### Level 3

[Recursive declarations](../../packages/checker/src/objects/recursion.rs) reserve a type before resolving its children. The checker tests for a finite construction. The IR names each recursive layout once. A [tree](../../conformance/level-3/recursive/tree.fa) can be matched and copied, and [destruction](../../conformance/level-3/destroy/recursive-tree.foreign.fa) follows the active payload and its children.

### Later work

A more compact native layout can omit the tag when the payload has unused values that identify the alternative. Links to other nodes must keep the owner's lifetime.
:::
