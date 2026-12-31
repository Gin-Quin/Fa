# Generics

Generics let a type or function work with any type that satisfies its constraints.

```fa
type User = { name: String }
let values: Array<Integer> = [2, 4]
let users: Map<String, User> = [("ada", { name = "Ada" })]
type Score = Integer where self is in 0..=200
```

In `first<Float>([1, 2])`, angle brackets supply a type and parentheses supply the values for the call. See [angle brackets and comparisons](#angle-brackets-and-comparisons) for the spacing rule.

## A type is a constraint

An annotation such as `someone: Named` places a **constraint** on the argument. A value of type `User` satisfies it because it has the required `name` field.

```fa
type Named = { name: String }
type User = { name: String, email: String }
function greet = (someone: Named) => console.log("Hello, {someone.name}!")

let user = User { name = "Ada", email = "ada@example.com" }
greet(user) -- Hello, Ada!
```

A generic parameter can express the same constraint while keeping the full type of its argument.

## Generic parameters

Write a type’s generic parameters immediately after its name. For a function, put them at the start of its signature.

```fa
type Point<NumberType> = {
	x: NumberType
	y: NumberType
}

function first = <Item>(items: Array<Item>): Item? => items.get(0)
```

The generic parameters belong to the signature. [Lambdas and function types](#generic-lambdas-and-function-types) can declare them too.

Separate multiple parameters with commas.

```fa
type Pair<Left, Right> = {
	left: Left
	right: Right
}

function swap = <Left, Right>(pair: Pair<Left, Right>) => Pair<Right, Left> {
	left = pair.right
	right = pair.left
}
```

### Type parameters and compile-time value parameters

The initial letter determines what a generic parameter receives.

- A **type parameter** starts with a capital letter and receives a type.
- A **compile-time value parameter** starts with a lowercase letter. Its annotation describes the type of the value.

```fa
type Matrix<Element, rows: Integer, columns: Integer> = {
	values: Array<Element>

	function get = (
		self
		row: Integer where self is in 0..rows
		column: Integer where self is in 0..columns
	) => self.values.get(row * columns + column)
}

type Transform = Matrix<Float, 4, 4>
let matrix: Matrix<Integer, 2, 2> = { values = [10, 20, 30, 40] }
console.log(matrix.get(1, 0)) -- 30
```

`rows` and `columns` constrain the two arguments of `get`. With two rows the compiler rejects `matrix.get(2, 0)`. The array can contain fewer than four items, so `get` returns an optional element.

A compile-time value must support exact equality. The compiler accepts Booleans, integers, strings, enumeration members, `Fields` values such as [key sets](/types/fields#key-sets), and arrays, tuples or objects made of them. The language also allows characters once available. Floats and functions cannot be compile-time parameters.

Equal values give the same type. For example, `Matrix<Float, 4, 4>` and `Matrix<Float, 2 + 2, 4>` denote the same type. If substitution leaves no value that meets the condition of an integer type, the result is `Never`. No value can satisfy the row parameter when `rows` is zero.

A limit in the condition of an [integer type](/values/numbers#limiting-the-values-of-an-integer) can be one of these values, like `rows` in `Integer where self is in 0..rows`.

Generic parameter lists are the only place where capitalization carries a meaning. Everywhere else, `PascalCase` for types and `camelCase` for values is a convention. See [naming](/types/declaring-types#naming).

## Constraints

A generic parameter can be constrained with `:`, followed by the constraint the argument must satisfy. Without a constraint, any type is accepted.

A **union** means "one of these types": the parameter is bound to exactly one member. An argument whose type satisfies exactly one member binds that member, so an `Array<(Integer where self >= 0)>` gives `Value = Integer`, and is passed as a read-only `Array<Integer>`.

```fa
type Point<NumberType: Integer | Float> = {
	x: NumberType
	y: NumberType
}

function sum = <Value: Integer | Float>(values: Array<Value>): Value => {
	mutable total: Value = 0
	for value in values {
		total += value
	}
	total
}
```

An **object type** means "has at least these fields", following [structural typing](/advanced/structural-typing):

```fa
function findById = <Entity: { id: Integer }>(
	entities: Array<Entity>
	id: Integer
): Entity? => {
	for entity in entities {
		if entity.id == id { return entity }
	}
	none
}
let users = [{ id = 1, name = "Ada" }]
console.log(findById(users, 1)?.name) -- Ada
```

Any type with an `id: Integer` field is accepted, with no declaration of intent.

A constraint can also require a method, written like a function field whose first parameter is `self`:

```fa
function describeAll = <Item: { describe: (self) => String }>(
	items: Array<Item>
) => {
	for item in items { console.log(item.describe()) }
}
type City = {
	name: String
	function describe = (self): String => self.name
}
describeAll([City { name = "Kyoto" }]) -- Kyoto
```

Any type with a `describe` method returning a `String` is accepted, and `item.describe()` calls the method of the actual type: this is how Fa gets polymorphism without traits or interfaces. This includes the types with `#private` fields: they are distinct from every other type, but they satisfy an object constraint through their public fields and methods.

A type that requires a method is a constraint only, not the type of a value: it is written as the constraint of a generic parameter (`<Item: Named>`), as the right side of a `type` alias, or spread into another object type, and a required method is called only on a value whose type is a generic parameter it constrains. Written anywhere else (a parameter, a variable, a return, a field, an element, an optional or a member of a union) it is an error (`GN019`): write `<Item: Named>` and `Item` there. A value that must carry its own function has a function field instead, `{ name: () => String }`.

### Copy conditions

The [ownership rules](/advanced/memory-management#explicit-copy) check whether each type argument supports the copies required by a generic body. These conditions follow the declaration across files, wrappers and callbacks.

```fa
function duplicate = <Item>(value: Item): Item => copy value
let values = [1, 2]
let independent = duplicate(values)
console.log(values, independent)
```

With those rules, an explicit copy accepts ordinary values and copyable structures. Copying a unique resource gives `MEM003`. Returning a borrowed structure without `copy` gives `MEM004`. Reading or passing a borrowed parameter adds no copy requirement. When a condition depends on the type being synchronized or mutated, each instantiation must prove the transfer or effect it needs.

### Checking generic code

A generic declaration must work under its declared constraints, even if it has no callers. For instance, removing the constraint on `Value` below would leave `*` undefined for some types and produce `GN016`.

```fa
function double = <Value: Integer | Float>(value: Value) => value * 2
console.log(double(2), double(1.25)) -- 4 2.5
```

Under a union constraint, each operation is checked once per member, and must give the same kind of result for every member: in `double` above, `value * 2` is an `Integer` for `Integer` and a `Float` for `Float`, so it is a `Value`, while `value / 2` is a `Float` for both. An operation valid for one member only, like `value.shiftLeft(1)`, is an error.

Code that depends on a compile-time value is checked when the value is supplied. This includes the selected branch of a [type function](/types/type-functions). The [compile-time loops and conditionals](/advanced/metaprogramming) follow the same rule.

Each use of a generic function is compiled for its actual parameters, so a method called on a type parameter is the method of the actual type.

### Constraints that use earlier parameters

A constraint can reference the parameters declared before it:

```fa
function select = <Entity, keys: Keys<Entity>>(
	entity: Entity
): Pick<Entity, keys> => pick(entity, keys)

type User = { name: String, email: String, password: String }
let user = User { name = "Ada", email = "a@example.com", password = "secret" }
let published = select<User, { name, email }>(user)
console.log(published.name, published.email) -- Ada a@example.com
```

Here, `keys` must be a [key set](/types/fields#key-sets) of `Entity`: `select<User, { age }>` is a compile error. See [type functions](/types/type-functions) for `Keys`, `Pick` and `pick`.

The same call works when `select` is imported, preserving the exact selected fields. Its derived result is computed by the compiler; an extra type argument cannot replace it (`GN007`).

## Default parameters

Generic parameters can have defaults, written with `=`:

```fa
type Collection<Item, Index = Integer> = {
	get: (index: Index) => Item?
}

type Names = Collection<String> -- Index is Integer
type NamesByKey = Collection<String, String> -- Index is String
```

## Using generics

### Inference

Generic parameters are inferred from the arguments, and from the expected type:

```fa
type Point<Number> = { x: Number, y: Number }
function first = <Item>(items: Array<Item>): Item? => items.get(0)
function sum = <Value: Integer | Float>(values: Array<Value>): Value => {
	mutable total: Value = 0
	for value in values { total += value }
	total
}

let point = Point { x = 12, y = 13 } -- Point<Integer>
let firstName = first(["Ada", "Alan"]) -- String?
let total = sum([1, 2, 3]) -- Integer
let ratio: Float = sum([1, 2, 3]) -- Float from the expected type
```

A parameter is found from, in this order:

1. the parameters given explicitly,
2. the expected type, to which literals adapt (`ratio` above),
3. the types of the arguments, where a literal has its [base type](/types/declaring-types#inferred-types-and-known-values): `["Ada", "Alan"]` is an `Array<String>`, and `[1, 2, 3]` an `Array<Integer>`,
4. the default of the parameter.

A parameter can also be found from another one: in `select = <Entity, keys: Keys<Entity>>` above, `Entity` gives the type of `keys`. A generic function passed as a value is given its parameters by the expected function type, as in `["Ada", "Alan"].map(identity)`.

If several choices remain or no argument fixes a type, write it explicitly. Here `let count = zero()` alone would give `GN015`.

```fa
function zero = <Output: Integer | Float>(): Output => 0
let count: Integer = zero()
let amount = zero<Float>()
```

### Explicit parameters

To give the parameters explicitly, write them between angle brackets right after the name of the type or of the function:

```fa
type Point<Number> = { x: Number, y: Number }
function sum = <Value: Integer | Float>(values: Array<Value>): Value => {
	mutable total: Value = 0
	for value in values { total += value }
	total
}
let point = Point<Float> { x = 12, y = 13 }
let total = sum<Float>([1, 2, 3])
let numbers = Set<Float>.from([1, 2, 3])
```

`sum<Float>` is itself a function, which is then called with `([1, 2, 3])`. Since generic parameters have their own brackets, a chain of calls is never ambiguous, even when a generic function returns a function:

```fa
function makeAdder = <Value: Integer | Float>(base: Value) =>
	(value: Value) => base + value

console.log(makeAdder<Float>(5)(3), makeAdder(5)(3)) -- 8 8
```

Supply compile-time values explicitly, as in `select<User, { name, email }>(user)`, or provide a default in the declaration.

On a built-in scalar type, parentheses are a [conversion](/types/type-conversion) and angle brackets a refinement:

```fa
function narrow = (reading: Integer) => Int8(reading) catch _ => 0
type Small = Integer where self is in 0..=100
let small: Small = 5
console.log(narrow(300), small) -- 0 5
```

A type outside the constraint gives `GN010`. Here `String` satisfies neither numeric alternative.

```fa
function double = <Value: Integer | Float>(value: Value) => value * 2
let bad = double<String>("Ada") -- error: GN010
```

### Angle brackets and comparisons

`<` and `>` are also the comparison operators. The tokenizer tells them apart without lookahead, with four rules that a reader can apply as easily:

1. `<` followed by whitespace (a space, a tab or a line break) is the comparison operator. Any other `<` opens a generic list, whatever comes before it.
2. Inside an open generic list, `>` always closes it. Outside one, `>` is the comparison operator.
3. A comparison inside a generic list goes in parentheses: `Choose<(count > 255), UInt16, UInt8>`, `Array<(Integer where self >= 0)>`. Parentheses, brackets and braces opened inside a generic list suspend it until they close, so `>` is the comparison operator again inside them.
4. `<=`, `>=`, `=>` and `->` are tokens of their own, so they are never generic brackets: in `Pool<people->bestFriend>`, `->` doesn't close the list.

```fa
type Choose<condition: Boolean, Then, Else> =
	if condition { Then } else { Else }
type Width<count: Integer> = Choose<(count > 255), UInt16, UInt8>
let index: Width<300> = 260
let pairs: Array<Tuple<Integer, String>> = [] -- two closing brackets
let handlers: Array<(event: String) => Void> = []
function fits = (value: Integer) => value < 300
console.log(fits(index)) -- true
```

A missing space in a comparison changes how the next token is read. In this example the parser reports an unclosed generic list once, then recovers in time to check the block.

```fa
if count<limit { console.log(count) } -- error: write `count < limit`
```

So a comparison is always written with whitespace after `<`, which the formatter does anyway, and a generic list starts on the line of its `<`: a `<` at the end of a line is a comparison. Its closing `>` can be on its own line:

```fa
type Lookup = Map<String, {
	id: Integer
	name: String
}>
```

A line break inside a generic list never separates two items: the items are separated by commas. A list too long for its line keeps its first item on the line of `<`, and continues after each comma, with `>` on its own line. This is how the formatter writes it, once breaking the object types and the parameters of the line is not enough:

```fa
type Registry<Key: String | Integer,
	Entry: { id: Key, name: String },
	Fallback: { name: String } = Entry
> = {
	entries: Map<Key, Entry>
	fallback: Fallback?
}
```

Fa can distinguish both forms using the character that follows `<` and the currently open brackets.

### Empty values

An empty literal gives nothing to infer from. The annotation on `numbers` and the explicit argument on `more` both fix `Item`. With neither, `let items = empty()` would give `GN015`.

```fa
function empty = <Item>(): Array<Item> => []

let numbers: Array<Integer> = empty()
let more = empty<Integer>()
mutable names: Array<String> = []
let scores = Array<Integer>.from([])
```

## Types versus values

Giving parameters to a generic type produces a **type**. Writing an object literal after a type produces a **value**:

```fa
type Pair<Left, Right> = {
	left: Left
	right: Right
}

type Entry = Pair<String, Integer>
let entry = Pair<String, Integer> { left = "age", right = 42 }
```

A generic type is a [type function](/types/type-functions): a function, evaluated at compile time, from its parameters to a type. Values are always created with braces: there is no positional constructor like `Pair("age", 42)`. See [creating values of a type](/types/declaring-types#creating-values-of-a-type).

## Generic methods

A method can use the parameters of its enclosing type. A method that modifies `self`, such as a push onto this stack, also needs a [mutation effect](/functions/defining-functions#mutating-parameters).

```fa
type Stack<Item> = {
	items: Array<Item>
	function top = (self): Item? => self.items.get(-1)
}
let stack: Stack<Integer> = { items = [1, 2] }
console.log(stack.top()) -- 2
```

A method can declare its own parameters at the start of its signature. Here `Item` comes from the stack and `Result` comes from the callback.

```fa
type Stack<Item> = {
	items: Array<Item>
	function map = <Result>(
		self
		transform: (item: Item) => Result
	) => Stack<Result> { items = self.items.map(transform) }
}
let stack: Stack<Integer> = { items = [1, 2] }
console.log(stack.map((n) => "item {n}").items) -- ["item 1", "item 2"]
```

## Generic errors

A callback can determine which [errors](/values/errors) escape from the enclosing function. In this example the compiler infers `Failure` for `E` from `read`.

```fa
type Failure = Errors { Empty }
function read = (n: Integer): Integer throws Failure =>
	if n == 0 { throw Failure.Empty } else { n }
function checked = <A, B, E>(
	input: A
	transform: (A) => B throws E
): B throws E => try transform(input)

console.log(checked(1, read) catch _ => -1) -- 1
console.log(checked(0, read) catch _ => -1) -- -1
```

## Generic lambdas and function types

A lambda can declare generic parameters. A function accepting that lambda can require it to handle more than one type. In this example each call to `applyToBoth` applies the same argument to an integer and a string. A callback such as `(value: Integer) => value` would fail with `E-GEN-2`.

```fa
function identity = <Value>(value: Value): Value => value
function applyToBoth = (
	transform: <Value>(value: Value) => Value
	number: Integer
	text: String
) => (transform(number), transform(text))

console.log(applyToBoth(identity, 1, "one"))
console.log(applyToBoth(<V>(value: V) => value, 2, "two"))
console.log(applyToBoth((value) => value, 3, "three"))
```

- **A value of a generic function type is known at compile time.** It is a named function or a lambda, given directly as an argument (see [where a generic function type is written](#where-a-generic-function-type-is-written)). A function that receives one is compiled for each function it receives, like a generic function for each of its parameters, so `transform(number)` and `transform(text)` call two compiled versions of `identity`, without boxing.
- **Generic function types are never inferred**: they come from an annotation, like `transform` above. A lambda without generic parameters is generic only when its expected type is.
- A generic function passed where a function type that isn't generic is expected is given its parameters by that type: in `["Ada", "Alan"].map(identity)`, `Value` is `String`.

### Where a generic function type is written

A generic function type is written in one place: as the type of a parameter of a function declared with `function` (a method included). Such a parameter receives:

- a named generic function, like `identity`,
- a lambda written as the argument,
- a parameter of the calling function that has a generic function type itself.

```fa
function applyToBoth = (
	transform: <Value>(value: Value) => Value
	number: Integer
	text: String
) => (transform(number), transform(text))
function applyTwice = (transform: <T>(item: T) => T) =>
	applyToBoth(transform, 1, "one")
console.log(applyTwice((value) => value)) -- (1, "one")
```

Storing a generic function type in a variable, return type, field, collection, lambda parameter or nested function type gives `GN030`. Name a generic lambda with `function`. A `let` binding may store a specific instance.

```fa
function identity = <Value>(value: Value): Value => value
let numberIdentity: (value: Integer) => Integer = identity
console.log(numberIdentity(42)) -- 42
```

A function is named by its `function` declaration only, generic or not, so there is nothing an alias could add. A function that would return a generic function is written as one generic function with more parameters.

### Async generic lambdas

The `async` keyword of an [async function](/advanced/concurrency) precedes `function` in a declaration. It precedes the generic parameters in a lambda or function type.

```fa
async function fetchAll = <Item>(urls: Array<String>): Array<Item> => ...

function forEach = (
	urls: Array<String>
	action: async <Item>(item: Item) => Void
) => ...

forEach(urls, async <Item>(item: Item) => {
	console.log("received")
})
```

`<Item> async (item: Item) => ...` is a syntax error. `async` is the only keyword written before a lambda: its effects (`throws`, `mutates`...) are written after its return type, with or without generic parameters.

### Enclosing generic parameters

A lambda written inside a generic function or type can use the generic parameters of its enclosing declaration.

A function satisfies a generic function type with the same number of parameters when each constraint of the type satisfies the function's constraint. A narrower constraint is `E-GEN-1`; a function that is not generic is `E-GEN-2`.

## What Fa deliberately leaves out

To keep the type system predictable, Fa has no:

- user-defined specialization or overloading,
- higher-kinded types,
- variance annotations,
- implicit conversions used to satisfy a constraint,
- overload resolution based on the return type.

Generic types, generic functions, structural constraints, compile-time value parameters, defaults and inference cover the cases these features are usually reached for.

:::implementation
## Implementation details

### Declaration checking

The [checker](../../packages/checker/src/generics.rs) registers a template in its declaring scope. [Abstract checks](../../packages/checker/src/generics/declarations.rs) use a distinct opaque type for each unconstrained parameter and visit the alternatives of a union constraint. The pass runs separately from the checked program. It validates independent bounds and defaults even when a value parameter delays the body.

### Application

The [inference pass](../../packages/checker/src/generics/inference.rs) considers supplied arguments, the expected result and the argument types. The checker reads parameter bounds in the defining scope and [constant values](../../packages/checker/src/generics/constants.rs) in the caller’s scope. The instance key includes the declaration, its scope and owner, and the bound arguments. Record constants use field order. An instance is reserved before its body so recursive calls can refer to it.

### Execution

The checker sends concrete functions and types to lowering. A [generic callback](../../packages/checker/src/generics/callables.rs) supplies slots for the instances its receiver calls. Each instance retains its captures. The interpreter and both JavaScript styles consume the same calls, closures and table fields in the [IR](../../design/intermediate-representation.md).
:::
