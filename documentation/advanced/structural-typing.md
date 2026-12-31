# Structural typing

Like TypeScript, Fa compares ordinary object types by **structure**. An object satisfies a type if it has all the required fields with compatible types. Two types can have different names and still accept the same values. A **nominal** type system also takes the identity of the declared type into account.

```fa
type Human = { name: String }
type Animal = { name: String }

let animal = Animal { name = "Zeus" }
let human: Human = animal

function logAnimalName = (animal: Animal) => console.log(animal.name)
logAnimalName(human) -- Zeus
```

:::note
A [reference](/values/declaring-values#references-with-use) can expose a narrower structural view of an object. The checker uses its declared shape for reads and checks each write against the original storage. Reactive `state` fields come later.
:::

## Types are constraints

Writing `value: Type` means that `value` **satisfies** `Type`. See [generics](/types/generics#a-type-is-a-constraint).

A compatible value needs no explicit conversion. The `as` keyword gives a name when [destructuring](/operations/destructuring) or in a branch of a [`when`](/control-flow/conditionals). To convert between different types, use a call like `Float(count)`. See [type conversion](/types/type-conversion).

## Supersets

An existing value can have more fields than a function requires. Here `logName` can read `name`, and the caller can still read `powers` after the call.

```fa
type Human = { name: String }
type SuperHuman = { ...Human, powers: String }

let superHuman = SuperHuman { name = "John", powers = "unlimited" }
function logName = (human: Human) => console.log(human.name)

logName(superHuman) -- John
console.log(superHuman.powers) -- unlimited
```

## What is compared

The checker compares the names and types of **public data fields**. A field and a method can't share a name in a type.

- **Methods** belong to the type written at the use site. After `let human: Human = animal`, `human.describe()` calls the method of `Human`.
- **Defaults** supply omitted fields in literals. Two types can have different defaults and still accept each other's values.
- **`readonly`** restricts writes. A function that writes a field from outside its type must receive a writable field. See [mutating through a narrower type](#mutating-through-a-narrower-type).
- A type with **`#private` fields** can only receive values of its own type. Its public fields can still satisfy a narrower type.
- With [reactive `state` fields](/advanced/reactivity#state-fields), writes through a narrower view must still notify the watchers.

```fa
type Human = {
	name: String
	function describe = (self): String => "a human named {self.name}"
}

type Animal = {
	name: String
	function describe = (self): String => "an animal named {self.name}"
}

let animal = Animal { name = "Zeus" }
let human: Human = animal

console.log(human.describe()) -- a human named Zeus
console.log(animal.describe()) -- an animal named Zeus
```

[Generic code](/types/generics#checking-generic-code) resolves a required method on the actual type. A type requiring a method, such as `{ describe: (self) => String }`, can only be used as a generic constraint (`GN019` elsewhere).

A union exposes compatible common members and calls the method of its actual alternative. Inferred unions preserve [written alternatives](/types/unions#written-alternatives-with-identical-fields) with different methods, even when their fields match. The same distinction applies to finalizers once ownership checks are available.

## Copying narrows, referencing does not

**Storing** a value in a narrower type keeps only the destination fields. Printing and equality see those fields. For example, two `Human` parameters compare equal when their names match, whatever other fields the original arguments have.

```fa
type Human = { name: String }
type SuperHuman = { ...Human, powers: String }

let superHuman = SuperHuman { name = "John", powers = "unlimited" }
let human: Human = superHuman
console.log(human) -- { name = "John" }
```

**Aliasing** a value with `use` gives a view of the same value. Its annotation limits which fields can be read through the alias.

```fa
type Human = { name: String }
type SuperHuman = { ...Human, powers: String }

let superHuman = SuperHuman { name = "John", powers = "unlimited" }
use human: Human = superHuman
console.log(human.name) -- John
console.log(human.powers) -- error (Human has no powers field)
```

Under the [ownership rules](/advanced/memory-management#copies-moves-unique-values-and-shared-handles), parameters borrow their arguments. A narrower view leaves the whole argument alive for the call. A synchronous call can borrow a fresh record selected by a conditional. If its branches require incompatible resource owners, call the function in each branch (`MEM003`).

Narrowing still follows the rules for each field. Ordinary fields copy. Owned collections move at last use or require `copy`. Unique fields cannot be duplicated. At a proven last use of a data record, the retained fields can transfer and unused fields are destroyed.

A resource retains all its fields for `destroy`, even when nested in a data record. Reading ordinary data leaves the resource with its owner. To keep data from an owned resource result, select the fields explicitly and write any required `copy` at that site. Implicit function adapters that would duplicate resource-owned data are rejected.

## Object literals have exactly the expected fields

When a type is expected, an object literal with an extra field is an error. The extra field could never be read.

```fa
type Point = { x: Integer, y: Integer }

let point: Point = { x = 12, y = 13, z = 14 } -- error (unexpected field z)
```

An existing value can be narrowed.

```fa
type Point = { x: Integer, y: Integer }
type Point3d = { ...Point, z: Integer }

let point3d = Point3d { x = 12, y = 13, z = 14 }
let point: Point = point3d
console.log(point) -- { x = 12, y = 13 }
```

The same rule applies to calls and collections. For an `Array<Point>`, `points.push({ x = 1, y = 2, z = 3 })` is an error.

A literal can leave out a field that has a default or whose type accepts `none` (see [objects](/values/objects)). An existing value must already have the field, even when it is optional.

```fa
type Human = { name: String }
type Contact = { name: String, email: String? }

let contact: Contact = { name = "Ana" } -- email is none
let human = Human { name = "Bao" }
let other: Contact = human -- error (Human has no email field)
```

If a union is expected, a literal must match one of its members. If a generic parameter is expected, the literal gives it the type of all the supplied fields. For instance, passing `{ id = 1, name = "Ana" }` to `readId` [below](#structural-constraints) infers `Item` as `{ id: Integer, name: String }`.

## Collections of supersets

Storing an element narrows it to the collection's item type. Storing a whole array in a narrower array type applies the same rule to every element.

```fa
type Human = { name: String }
type Hero = { ...Human, powers: String }

let hero = Hero { name = "John", powers = "unlimited" }
mutable humans: Array<Human> = []
humans.push(hero)
console.log(humans) -- [{ name = "John" }]

let heroes = [hero]
let people: Array<Human> = heroes
console.log(people) -- [{ name = "John" }]
```

A function that reads an `Array<Human>` can receive an `Array<Hero>`. The same rule applies to the **values** of a `Map` or `GrowingMap`.

```fa
type Human = { name: String }
type Hero = { ...Human, powers: String }

let hero = Hero { name = "John", powers = "unlimited" }
let team: Map<Integer, Hero> = [(7, hero)]

function logNames = (people: Map<Integer, Human>) => {
	for (id, person) in people {
		console.log(id, person.name)
	}
}

logNames(team) -- 7 John
let people: Map<Integer, Human> = team
console.log(people.get(7)) -- { name = "John" }
```

**Map keys and set elements must match exactly**, even for reads. Dropping fields can change the hash or make two keys equal. A `Map<Hero, Integer>` cannot stand in for a `Map<Human, Integer>`, and a `Set<Hero>` cannot stand in for a `Set<Human>`. The growing variants follow the same rule. A reference to a set element or map key is [read-only](/advanced/reference-checking#use-and-mutable-use).

A function can borrow a collection for reading without copying its elements. Storing a narrower copy while keeping the original requires `copy`. A function that mutates the collection must accept its actual element type. Otherwise it could add a `Human` without `powers` to an `Array<Hero>`. A generic parameter preserves the full element type.

```fa
type Human = { name: String }
type Hero = { ...Human, powers: String }
mutable heroes = [Hero { name = "John", powers = "unlimited" }]

function addJohn = (humans: Array<Human>) mutates humans => {
	humans.push({ name = "John" })
}

addJohn(heroes) -- error (addJohn could insert a Human into an Array<Hero>)

function keepNamed = <Item: Human>(items: Array<Item>) mutates items => {
	items.deleteWhere((item) => item.name == "")
}

keepNamed(heroes) -- Item is Hero
```

## Mutating through a narrower type

A field can have a more precise type when read. For example, an `Integer where self is in 0..=10` is an `Integer`. With `mutates`, a function can only receive a value whose written fields have **exactly** the types it writes.

```fa
type Scored = { score: Integer }
type Player = { name: String, score: Integer where self is in 0..=10 }

function penalize = (scored: Scored) mutates scored => {
	scored.score = -5
}

mutable player = Player { name = "Ana", score = 3 }
penalize(player) -- error (-5 is outside the range of player.score)
```

The same rule prevents writing a `String` into a `"ready" | "done"` field or a `Human` into a `SuperHuman` field.

Only the places named by `mutates` count, down to the fields actually written. A function that writes `player.name` can accept a `Player` with a narrower `score`. A function that writes `contact.address.city` needs an exact match for `city` alone. A `readonly` field cannot be written from outside its type. The order of the fields is part of a type here: a function that adds a `{ name: String, count: Integer }` to an array cannot receive an array of `{ count: Integer, name: String }`.

A function that changes an object through a union needs a place that stores the same union. An object given to a union, or a union whose objects have other fields, is converted for the call, and the change would be lost (`EF004`):

```fa
type Circle = { kind: "circle", radius: Integer }
type Square = { kind: "square", side: Integer }
type Shape = Circle | Square

function grow = (shape: Shape) mutates shape => {
	if shape.kind == "circle" { shape.radius += 1 } else { shape.side += 1 }
}

mutable circle = Circle { kind = "circle", radius = 1 }
mutable shape: Shape = Circle { kind = "circle", radius = 1 }
grow(circle) -- error, the place stores a `Circle`
grow(shape)
```

A function that only reads the union accepts both. An object that owns a resource, a task or a `Subscription` has no copy, so it can't be converted for the call, nor compared with a value of the union (`MEM003`). Declare its place with the type of the union.

## Structural constraints

A [generic constraint](/types/generics#constraints) can describe a shape that any type with the required fields satisfies.

```fa
type User = { id: Integer, name: String }
type Product = { id: Integer, price: Integer }
type Comment = { text: String }

function readId = <Item: { id: Integer }>(item: Item): Integer => item.id

readId(User { id = 1, name = "Ana" }) -- 1
readId(Product { id = 7, price = 12 }) -- 7
readId(Comment { text = "Hello" }) -- error (Comment has no id field)
```

`Item` is inferred from the argument and names its full type. A function returning `Item` returns a `User` when given a `User`.

## Keeping the type of the argument

Inside a function, only the fields of the declared parameter type are available. For a direct call, a result written [`Type<parameter>`](/types/type-functions#typevalue) keeps the full object type of the argument. An unannotated copy of the parameter can keep those extra fields.

```fa
type Human = { name: String }
type SuperHuman = { ...Human, powers: String }

function renamed = (human: Human, name: String): Type<human> => {
	mutable duplicate = human
	duplicate.name = name
	duplicate
}

let superHuman = SuperHuman { name = "John", powers = "unlimited" }
let clark = renamed(superHuman, "Clark")
console.log(clark.powers) -- unlimited
let john = renamed(Human { name = "Ana" }, "John") -- a Human
```

Each call must respect the actual type of the field being written. Here `duplicate.name = name` writes a `String`, so `renamed` cannot accept an object whose `name` is limited to `"Ana" | "Bao"` (`EF004`).

A single-expression body returning the parameter itself also preserves its type. An explicit `Human` result or a local copy annotated `Human` drops `powers`.

```fa
type Human = { name: String }
type SuperHuman = { ...Human, powers: String }

function same = (human: Human) => human
function nameOnly = (human: Human): Human => {
	let duplicate: Human = human
	duplicate
}

let hero = SuperHuman { name = "John", powers = "unlimited" }
console.log(same(hero).powers) -- unlimited
console.log(nameOnly(hero)) -- { name = "John" }
```

`Type<human>` is shorthand for a generic parameter. The signature of `renamed` could also be written `<Item: Human>(human: Item, name: String): Item`. Use an explicit generic parameter to keep the type through a wrapper or inside a type such as `Array<Item>`. A function value with a fixed `Human` result exposes only that result.

With reference checking, a `use` alias and the variable of a `for` loop must also retain the full type of the value they designate, whatever their annotation. Checks on written fields must apply through imports, aliases and wrappers.

## When you want types to be distinct

Two names for `Integer` are interchangeable.

```fa
type UserId = Integer
type ProductId = Integer

let userId: UserId = 12
let productId: ProductId = userId -- valid
```

Give the types different shapes to keep them apart.

```fa
type UserId = { user: Integer }
type ProductId = { product: Integer }

let userId = UserId { user = 12 }
let productId: ProductId = userId -- error (different fields)
```

A single-member named union also gives each type its own identity.

```fa
type UserId = Union { User = Integer }
type ProductId = Union { Product = Integer }
```

## Structural typing and unions

A value belongs to the anonymous union `String | Integer` when it is a string or an integer. The members must be [distinguishable at runtime](/types/unions#members-must-be-distinguishable).

```fa
function describe = (value: String | Integer): String => when value is {
	String => "a string"
	Integer => "an integer"
}

describe("hello") -- "a string"
describe(42) -- "an integer"
```

Named unions distinguish members by name. `MyUnion.Car` and `MyUnion.House` stay distinct even if their fields match. See [unions](/types/unions).

:::implementation
## Implementation details

### Level 2

The [checker](../../design/checker.md#518-types-and-objects) compares an existing object with the destination recursively by field name. A literal must supply exactly the expected fields after spreads, defaults and implicit `none` values. A copy can drop extra fields or restore the destination order. [Direct calls returning a parameter](../../packages/checker/src/generics/returned.rs) can specialize the function on the argument's object type and check writes again.

[Structural records](../../design/intermediate-representation.md#structural-records) describe the destination shape. The [store check](../../packages/checker/src/record_stores.rs) adds or removes object alternative tags in nested fields and collections. When a map value type changes, it builds the destination in iteration order with the same keys. Generated function adapters apply the same check to arguments and results. Every engine uses the checked destination for printing and equality.

### Level 3

[Structural views](../../packages/checker/src/access/views.rs) retain the original layout and map visible fields to storage by name. A function interface describes effects relative to its parameters. A call checks the fields that can change, including their bounds and [destructor obligations](../../packages/checker/src/checked/cleanup.rs). An owned projection [releases omitted resources](../../conformance/level-3/destroy/nested-assignment.foreign.fa) when it consumes its input.

### Later work

Native layout can represent a single-field object with the layout of its field and specialize a direct call on field offsets and element stride. An indirect call will need access to the actual layout.
:::
