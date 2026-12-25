# Objects

An object groups named fields. Ordinary objects have value semantics. Changing a mutable copy leaves the original alone.

```fa
let original = { count = 1 }
mutable duplicate = original

duplicate.count = 2
console.log(original.count) -- 1
```

:::note
Objects support [references with `use`](/values/declaring-values#references-with-use), [moves and explicit copies](/advanced/memory-management) and [mutating methods](/functions/defining-functions#mutating-parameters).
:::

Under the [ownership rules](/advanced/memory-management), a recursive object or one that owns a collection or recursive value moves at last use. Keeping both owners requires `copy object` (`MEM004`). An object owning a task or resource is unique (`MEM003`). To refer to the same object without copying it, use a [`use` reference](/values/declaring-values#references-with-use).

## Anonymous objects

An object literal can contain inferred or annotated fields, nested objects and functions. Declare [methods](#methods-and-function-pointers) in a named type.

```fa
let example = {
	message = "hello world"
	label: String | Integer = "Hello"
	note: String? = "Hello"

	nested = { count = 3 }

	add = (a: Integer, b: Integer) => a + b
}

console.log(example.add(example.nested.count, 1)) -- 4
```

A field without an annotation has the [widened type](/values/declaring-values#inferred-types) of its value. Here `message` is a `String` and `count` is an `Integer`. Immutability applies to nested fields too.

```fa
let example = { nested = { count = 3 } }
example.nested.count += 1 -- error (example is immutable)
```

### Field shorthand

A field written alone uses the value of the same name. For instance, `{ id }` means `{ id = id }`.

```fa
type Person = { name: String, age: Integer }
let name = "Ana"
let age = 30

let person = Person { name, age }
let older = Person { name, age = 31 }
```

Where a [key set](/types/fields#key-sets) is expected, as in `Pick<User, { name, email }>`, the braces select keys. See [braces](/getting-started/syntax-basics#braces) for where `{` opens an object and where it opens a block.

### Spreading a value

A spread (`...`) puts the public fields of an existing object into a new one. A field written after a spread replaces the copied value and must fit its type.

```fa
type Settings = { host: String, port: Integer, secure: Boolean }

let defaults = Settings { host = "localhost", port = 80, secure = false }
let custom: Settings = { ...defaults, port = 8080 }

console.log(defaults.port, custom.port) -- 80 8080
```

A later spread can replace fields from an earlier spread. If a spread would overwrite a field written explicitly, put the spread first.

A literal cannot introduce extra fields through a spread. To keep only some fields of a wider object, first store it in a value of the narrower type, as in `let human: Human = hero`. See [structural typing](/advanced/structural-typing#object-literals-have-exactly-the-expected-fields).

The [copy and move rules](/advanced/memory-management#copies-moves-unique-values-and-shared-handles) also apply to spreads. Ordinary fields copy. Owned structures require an explicit copy or a proven transfer, and unique fields cannot be duplicated.

## Accessing object fields

Use `.` to read a field. Chain accesses to reach nested fields.

```fa
let account = { name = "Ana", settings = { secure = true } }
console.log(account.name, account.settings.secure) -- Ana true
```

## Updating several fields

Use `.=` to assign several fields of a `mutable` object at once. Fa evaluates all the values from left to right before assigning the fields in the written order. This lets you swap two fields in one update.

```fa
mutable point = { x = 1, y = 2 }
point .= { x = point.y, y = point.x }
console.log(point) -- { x = 2, y = 1 }
```

- Write an object literal on the right. [Shorthand](#field-shorthand) is allowed. A variable in place of the literal or a spread inside it is an error.
- Each field must exist, appear once at most and receive a value of its type.
- The update is shallow. To update a nested object, write `settings.build .= { minify = false }`.
- `.=` updates the object in place. Assigning `settings = { ...settings, port = 8080 }` replaces it with a new object. Under the reference rules, references to the updated object stay valid.
- With [mutating parameters](/functions/defining-functions#mutating-parameters), only the fields assigned count as mutated. For example, `settings .= { port = 8080 }` needs only `mutates settings.port`.

## Declaring an object type

Use `type` to give an object type a name. Each field needs a type annotation, a default value or both.

```fa
type Point = { x: Integer, y: Integer }

type Marker = {
	label = "Here"
	position: Point
	note: String?
	color: String? = "red"
}

let marker = Marker { position = { x = 3, y = 4 } }
console.log(marker.label, marker.note, marker.color) -- Here none red
```

A literal must supply every required field without a default. Fa evaluates the written fields and spreads in source order. It then fills in missing values in the order of the field declarations.

- A default expression runs each time a literal omits that field. It cannot refer to other fields of the object.
- A default without a type annotation gives the field the widened type of the default value. Here `label` is a `String`.
- An optional field without a default receives `none`. Writing `color = none` explicitly overrides the default `"red"`.

## Creating an object

When the expected type is known, write the literal directly. A variable annotation, a function parameter or an enclosing field can supply the type.

```fa
type Point = { x: Integer, y: Integer }
let origin: Point = { x = 0, y = 0 }

function sum = (point: Point) => point.x + point.y
console.log(sum({ x = 3, y = 4 })) -- 7
```

When there is no expected type, write the type before the literal. For a generic type, include the [type arguments](/types/generics) before the braces.

```fa
type Point<NumberType> = { x: NumberType, y: NumberType }

let origin = Point<Integer> { x = 0, y = 0 }
let center = Point<Float> { x = 1.5, y = 2.5 }
```

Use braces to create an object. Calls like `Point(3, 4)` and `Point(x = 3, y = 4)` are errors. To compute fields, declare an **associated function** inside the type. It takes no `self` parameter. `Self` names the enclosing type.

```fa
type Point = {
	x: Integer
	y: Integer

	function diagonal = (n: Integer): Self => Self { x = n, y = n }
}

let origin = Point { x = 0, y = 0 }
let start = Point.diagonal(3)
console.log(start) -- { x = 3, y = 3 }
```

Writing the type twice produces a warning. Omit the second `Point` here.

```fa
type Point = { x: Integer, y: Integer }
let origin: Point = Point { x = 0, y = 0 } -- warning W-OBJ-1
```

## Methods and function pointers

A **method** belongs to the type. Declare it with `function` and write `self` as its first parameter, without a type annotation. A **function pointer** is a field holding a function. Each instance can supply its own function and a mutable instance can replace it.

```fa
type Button = {
	label: String
	onClick: () => Void

	function describe = (self): String => "Button {self.label}"
}

mutable button = Button {
	label = "Save"
	onClick = () => console.log("hello")
}

button.onClick() -- hello
button.onClick = () => console.log("hello again")
button.onClick() -- hello again
console.log(button.describe()) -- Button Save

let describe = Button.describe
console.log(describe(button)) -- Button Save
```

Methods take no space in each instance and cannot be replaced. A field and a method cannot share a name. Use `Button.describe` to get a function that takes the instance first. On an instance, call the method with `button.describe()`. To keep that instance for later, write `() => button.describe()`.

A method call uses the type written where the value is used. After `let human: Human = hero`, `human.describe()` calls the method of `Human`, even if `Hero` declares its own. See [what is compared](/advanced/structural-typing#what-is-compared).

Like other parameters, `self` is read-only by default. A method that modifies its object must declare `mutates self` or a specific field, and can only be called on a mutable value. See [defining functions](/functions/defining-functions#methods-and-function-pointers).

## Readonly fields

A `readonly` field can be supplied in a literal. Assigning it from outside the type is an error even on a mutable instance.

```fa
type Account = { readonly balance: Integer = 0 }
mutable account = Account { balance = 100 }
account.balance = 1000 -- error (balance is readonly)
```

Only a mutating method of the declaring type can change such a field.

```fa
type Account = {
	readonly balance: Integer = 0

	function deposit = (self, amount: Integer<min = 0>)
		mutates self.balance
	=> {
		self.balance += amount
	}
}

mutable account = Account {}
account.deposit(100)
console.log(account.balance) -- 100
```

## Private fields

A field or method whose name starts with `#` is private. Only functions of its type can use it. A literal outside the type must omit private fields. Each must have a default or accept `none`, or only the type's own functions can construct the object.

```fa
type Counter = {
	#count: Integer = 0

	function create = (n: Integer): Self => Self { #count = n }
	function current = (self): Integer => self.#count
}

let empty = Counter {}
let seven = Counter.create(7)
let duplicate = seven

console.log(empty.current(), duplicate.current()) -- 0 7
console.log(empty == seven) -- true
console.log({ ...seven }) -- {}
```

A copy of the same type keeps private data. Printing, comparing and spreading a value expose only public fields. A type with private fields is **nominal**. A value from a different declaration cannot satisfy that type by having the same fields. Its public fields can still be used through a [narrower type](/advanced/structural-typing).

## Object inheritance

A type spread (`...`) copies the public data fields of the parent in order, including their defaults and `readonly` flags. The child gets its own methods and private fields only.

```fa
type Parent = {
	readonly id: Integer
	size = 13
}

type Child = {
	...Parent
	name: String
}

let child = Child { id = 4, name = "red" }
console.log(child.size) -- 13
```

Use [`Pick` and `Omit`](/types/type-functions#built-in-type-functions) to include or exclude specific fields.

```fa
type Parent = { id: Integer, name: String, size: Integer }

type Label = {
	...Pick<Parent, { name }>
	color: String
}

type Entry = {
	...Omit<Parent, { size }>
	active: Boolean
}
```

A field given twice with the same type appears once. If the types differ, the declaration is ambiguous.

```fa
type ParentA = { foo: String }
type ParentB = { foo: Integer, bar: String }

type Child = {
	...ParentA
	...ParentB -- error (foo has two different types)
}
```

Resolve the conflict by omitting the field from one parent. See [type operations](/types/operations#spread).

```fa
type ParentA = { foo: String }
type ParentB = { foo: Integer, bar: String }

type Child = {
	...ParentA
	...Omit<ParentB, { foo }>
}

let child = Child { foo = "one", bar = "two" }
```

## Comparing objects

`==` and `!=` compare objects [structurally](/advanced/structural-typing). They compare the public data fields of the accepting type, including nested values. Private fields and relation fields are excluded. Objects whose type contains a function pointer cannot be compared. Object identity is unobservable. See [equality](/operations/logical#equality).

```fa
type Point = { x: Integer, y: Integer }
let a = Point { x = 1, y = 2 }
let b = Point { x = 1, y = 2 }

assert a == b
assert a != Point { x = 2, y = 1 }
```

:::implementation
## Implementation details

### Level 2

The [checker](../../design/checker.md#518-types-and-objects) records the declared field order, types, defaults and writability. A literal evaluates explicit values and spreads in source order, then supplies missing defaults. The IR builds a record in the destination order. A copy to a narrower type keeps only the destination fields.

The [checker tracks field paths](../../packages/checker/src/field_facts.rs) rooted in a local or parameter. Narrowing changes the type of a read. A later assignment still uses the declared type of the field, so an optional field can receive `none` again.

The [object programs](../../conformance/level-1/objects/) exercise construction, defaults, nested writes, value spreads and updates. The [method programs](../../conformance/level-2/methods/) cover calls, references through types, private members and type inheritance. A private field has a slot in the record. A method is a function that takes the receiver first.

### Level 3

The [checker](../../packages/checker/src/objects.rs) checks field writes in the declaring type's scope. A [method](../../conformance/level-3/effects/readonly-method.fa) keeps that permission when stored. A narrower view cannot [grant access to readonly fields](../../packages/checker/tests/cases/effects/readonly-place.fa) of a different owner.

### Later work

Native code can store an object inline on the stack or inside its enclosing value and construct a result in the caller's slot when this preserves evaluation order.
:::
