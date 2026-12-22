# Fields

A `Fields` type is a set of named flags. A value can hold any combination, including no flags at all. For a single choice, use an [enumeration](/types/enumerations).

`Fields` types are [structural](/advanced/structural-typing). Two declarations with the same flags in the same groups and order denote the same type. The order determines the [bits](#representation).

## Field sets

List the flags in braces. When the expected type is known, you can leave out the type name. A single flag such as `Permissions.write` is itself a set.

```fa
type Permissions = Fields { read, write, admin }

let guest: Permissions = {}
let reader = Permissions { read }
let editor: Permissions = { read, write }

let readWrite = Permissions.read + Permissions.write
let readOnly = readWrite - Permissions.write
assert readWrite == editor
assert readOnly == reader
```

Use `+` to combine flags, `-` to remove them and `is in` to test membership. The operators `+=` and `-=` update a mutable set. Other arithmetic operators are errors.

```fa
type Permissions = Fields { read, write, admin }

mutable permissions: Permissions = { read, admin }
permissions += Permissions.write
permissions -= { admin }

if Permissions.write is in permissions {
	console.log("write access granted")
}
```

## Representation

A field set uses one bit per flag in an unsigned integer. A type with 12 flags needs 12 bits, which fit in two bytes. A `Fields` type has at most 128 flags, counting the members of its groups. An integer conversion must fit every possible value of the set. For larger sets, use `UInt64` or `UInt128`.

```fa
type MyFields = Fields { foo, bar, baz }

assert Integer(MyFields { foo }) == 0b001
assert Integer(MyFields { foo, bar }) == 0b011
```

## Nested fields

Naming a group selects every flag in it. A value may contain an empty group such as `nested {}`. A declaration requires at least one member in each group.

```fa
type MyFields = Fields { foo, bar, nested { baz1, baz2 } }

let group = MyFields { nested }
let one = MyFields { foo, bar, nested { baz1 } }
let both = MyFields { foo, bar, nested { baz1, baz2 } }

assert group == MyFields { nested { baz1, baz2 } }
assert group is in both
assert group is not in one
```

A set is in another when every selected flag is present. In the example, `group` requires both `baz1` and `baz2`. Bits follow declaration order, with the group's flags taking the group's place.

## String representation

```fa
type MyFields = Fields { foo, bar, nested { baz1, baz2 } }

let myFields = MyFields { foo, bar, nested { baz1, baz2 } }

assert Integer(myFields) == 0b1111

assert myFields.toStringArray() == ["foo", "bar", "nested.baz1", "nested.baz2"]
```

A set prints as a key set, for example `{ read, nested { write } }`, and `{}` when empty.

### Matching and JSON

Use `is` and `is not` to compare an exact set. A key set such as `{ read }` uses the subject's `Fields` type. Alternatives work here too. A successful match against a set proves that an optional subject holds a value. The other branch can still hold a different set or `none`.

```fa
type Permissions = Fields { read, write }

function check = (permissions: Permissions) => {
	console.log(permissions is Permissions.read)
	console.log(Permissions.read is in permissions)
}

check({ read, write }) -- false, then true
```

In `when`, each pattern of the same `Fields` type matches an equal set. Use `else` to handle the remaining combinations.

```fa
type Permissions = Fields { read, write }

function access = (permissions: Permissions) => when permissions is {
	{} | Permissions.read => "no writing"
	else => "can write"
}
console.log(access({ write }))
```

JSON support is planned. The JSON representation is an array of flag paths like `["read","nested.write"]`, in the order returned by `toStringArray()`. Parsing accepts a group's name for all its flags. An unknown name raises `JsonError`.

## Key sets

A literal like `{ foo, nested { bar } }` is a **set of keys** wherever a `Fields` type is expected, including in the key-taking [type functions](/types/type-functions). In an object literal, `{ foo }` is shorthand for `{ foo = foo }`.

```fa
type MyType = { foo: String, bar: Integer }

type Picked = Pick<MyType, { foo }> -- { foo: String }
type Omitted = Omit<MyType, { foo }> -- { bar: Integer }
```

A key set can select individual fields of a nested object.

```fa
type MyType = {
	foo: {
		bar: Integer
		baz: Integer
	}
}

type Trimmed = Omit<MyType, { foo { baz } }> -- { foo: { bar: Integer } }
```

Naming every member of a group is the same as naming the group. `Omit<MyType, { foo { bar, baz } }>` removes the field `foo`. `Pick<MyType, { foo { bar, baz } }>` keeps the whole field.

`Keys` produces a `Fields` type with a flag for each public data field. `DeepKeys` descends into nested objects. Methods and `#private` fields never appear in either set.

```fa
type Settings = {
	port: Integer
	server: { name: String, enabled: Boolean }
	#token: String = ""
	function name = (self) => self.server.name
}

type Top = Keys<Settings> -- Fields { port, server }
type All = DeepKeys<Settings> -- Fields { port, server { name, enabled } }

let group: Top = { server }
let leaves: All = { port, server { enabled } }
assert All.server.enabled is in leaves
```

With [recursive types](/types/unions#unions-and-recursion), `DeepKeys` stops at a recursive field. It includes the field itself and skips its children.

### Key sets as compile-time parameters

A function can take a key set as a [compile-time value parameter](/types/generics#type-parameters-and-compile-time-value-parameters). Put the subject type first. Use `Pick` or `Omit` to describe the result type, and `pick` or `omit` to construct the result value.

```fa
type User = { name: String, email: String, active: Boolean }

function select = <T, keys: Keys<T>>(item: T): Pick<T, keys> => pick(item, keys)

let user = User { name = "Ada", email = "ada@example.com", active = true }
let published = select<User, { name, active }>(user)
console.log(published) -- { name = "Ada", active = true }
```

The compiler never infers a compile-time key set. Supply [explicit arguments](/types/generics#explicit-parameters) before the runtime call, including through an imported function or an import alias.

### Generating code for each key

The `@for` and `static` examples below require compile-time evaluation, planned for level 7. A loop over `DeepKeys<Value>` can generate code for each selected field.

```fa planned
function logProperties = <Value, keys: DeepKeys<Value>>(value: Value) => {
	@for key in keys {
		console.log("{key} = {value[key]}")
	}
}

type Settings = {
	foo: Integer
	bar: Integer
	baz: Integer
	nested: {
		foo: Integer
		bar: Integer
	}
}

let settings: Settings = {
	foo = 12
	bar = 13
	baz = 14
	nested = {
		foo = 15
		bar = 16
	}
}

logProperties<Settings, { foo, baz, nested { foo } }>(settings)
```

`@for` visits leaf paths in declaration order. A group selects all its leaves. Here the compiler generates three `console.log` calls with no runtime lookup. Each `key` is a compile-time path printed with dots, such as `"nested.foo"`. The expression `value[key]` reads the field at that path with its own type.

The compiler checks the unrolled body once per key. A diagnostic for an invalid body (`TF011`) names the key and points to the application. Repeated errors are reported once.

A key set declared with `static` works the same way.

```fa planned
static loggedKeys: DeepKeys<Settings> = { foo, nested { bar } }

@for key in loggedKeys {
	console.log("{key} = {settings[key]}")
}
```

:::implementation
## Implementation details

The [checker](../../design/checker.md#527-fields) assigns consecutive bits to leaf paths in declaration order. The checked type records the ordered paths. Membership, equality, integer conversion and name listing all use this assignment.

JavaScript uses numbers through 32 flags and `BigInt` for wider sets. The interpreter follows the same mask semantics through 128 flags. The [tests](../../conformance/level-1/fields/) exercise the boundary, nested groups and the order of printed names.

The [type functions](../../packages/checker/src/type_functions.rs) derive paths from the public fields in declaration order. [Key set programs](../../conformance/level-2/key-sets/) cover nested selection and value projection. [Compile-time arguments](../../conformance/level-2/generics/constant-collections.fa) carry the selected flags into specialized functions.
:::
