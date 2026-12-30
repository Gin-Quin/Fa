# Types at runtime

Types live at compile time. To use type information at runtime, you have to turn a type into a value, which is what the operations on this page do.

They run at compile time, so they can only be applied to types the compiler knows, and the value they produce is baked into the output. Like every compile-time operation, they are deterministic.

## `@typeToString(Type): String`

Returns the name of a type as a string.

```fa
let name = @typeToString(String)
-- name is "String"

let numbers = [1, 2, 3]
let listType = @typeToString(Type<numbers>)
-- listType is "Array<Integer>"
```

`Type<value>` returns the type of a value: see [type functions](/types/type-functions#typevalue).

Since types are [structural](/advanced/structural-typing), two names can designate the same type. The name written in the call is the name returned:

```fa
type UserId = Integer
type Point<Value> = { x: Value, y: Value }

assert @typeToString(UserId) == "UserId"
assert @typeToString(Point<Integer>) == "Point<Integer>"
assert @typeToString({ x: Integer, y: Integer }) == "{{ x: Integer, y: Integer }}"
```

Inside another type, and for `Type<value>`, the name is that of the declaration of the type: an object type, a `Union`, an `Enum` or a set of fields. When several declarations give the same type, one of them names it: the first that is not an alias of another. Any other alias is replaced by its type: with `type Id = Integer | String`, `@typeToString(Array<Id>)` is `"Array<Integer | String>"`.

A type without a name is written out: the fields of an object in declaration order, the members of a union in an order that the compiler chooses, a ranged integer with the bounds that differ from its base type (`Integer<min = 0>`), and a function type with its parameter names, its result and its errors.

## `@typeToSchema(Type): Schema`

Returns a description of a type as an ordinary value, of the built-in type `Schema`.

```fa
type MyType = { foo: String = "hello", bar: Integer? }

let myTypeSchema = @typeToSchema(MyType)

assert myTypeSchema == Schema.Named {
	name = "MyType"
	definition = Schema.Object {
		properties = [
			{
				name = "foo"
				definition = Schema.String
				isReadonly = false
				default = Schema.StringLiteral { value = "hello" }
			}
			{
				name = "bar"
				definition = Schema.Union {
					items = [Schema.Integer { bits = 64 }, Schema.None]
				}
				isReadonly = false
			}
		]
	}
}
```

Because the schema is a normal value, you can serialize it, send it over the network, or use it to drive validation:

```fa
use { Json } = std.json

type User = { name: String }
let schema = @typeToSchema(User)
let json = Json.stringify(schema)
```

### The `Schema` type

`Schema` is a [named union](/types/unions#named-unions), with one member per kind of type:

| Member | Data | Describes |
| --- | --- | --- |
| `Schema.Named` | `name: String`, `definition: Schema` | a type used through a name, like `MyType` or `Point<Integer>` |
| `Schema.Reference` | `name: String` | a recursive use of the enclosing `Schema.Named` with this name |
| `Schema.Boolean`, `Schema.String`, `Schema.Bytes`, `Schema.Percentage`, `Schema.BigInt`, `Schema.None`, `Schema.Never`, `Schema.Void` | none | the type of the same name |
| `Schema.Integer` | `bits: 8 \| 16 \| 32 \| 64 \| 128`, `signed: Boolean = true`, `min: BigInt?`, `max: BigInt?` | an integer type, with its range when it is narrower than its storage |
| `Schema.Float` | `bits: 32 \| 64` | a float type |
| `Schema.BooleanLiteral`, `Schema.IntegerLiteral`, `Schema.FloatLiteral`, `Schema.StringLiteral` | `value`, of the matching type (`BigInt` for integers) | a literal type |
| `Schema.Object` | `properties: Array<SchemaProperty>` | an object type, its fields in declaration order |
| `Schema.Union` | `items: Array<Schema>` | an anonymous union |
| `Schema.NamedUnion` | `errors: Boolean`, `members: Array<SchemaMember>` | a `Union` or an `Errors` type |
| `Schema.Enum` | `members: Array<{ name: String, value: Integer }>` | an enumeration |
| `Schema.Fields` | `flags: Array<SchemaFlag>` | a `Fields` type |
| `Schema.Tuple` | `items: Array<Schema>` | a tuple |
| `Schema.Collection` | `kind: String`, `key: Schema?`, `item: Schema` | a collection: `kind` is its name (`"Array"`, `"Map"`, ...), and `key` is set for maps |
| `Schema.InlineArray` | `item: Schema`, `capacity: Integer<min = 0>` | an inline array, including its fixed capacity |
| `Schema.Function` | `parameters: Array<SchemaProperty>`, `returns: Schema`, `errors: Schema?`, `isAsync: Boolean` | a function type |

`Schema.InlineArray` retains both the item type and the capacity. `TypeFromSchema` reconstructs the same `InlineArray<Item, capacity>` and rejects a capacity outside 0…4,294,967,295 or a non-integer capacity. The capacity is a count, not a map key.

A `Schema.Function` describes the parameters, the result, the errors and `async`, but not the `requires`, `mutates` and `invalidates` effects. A task and a subscription have no schema (`TF044`). The schema of an object lists its public fields: not its methods, nor its private fields.

With:

```fa
type SchemaProperty = {
	name: String
	definition: Schema
	isReadonly: Boolean
	default: Schema?
}
type SchemaMember = { name: String, definition: Schema? }
type SchemaFlag = { name: String, flags: Array<SchemaFlag> }
```

These types are in the prelude, like `Schema`. The `default` of a property is the literal type of its default value when that value is a literal, and `none` otherwise. A recursive type is described once: inside its own definition, it is a `Schema.Reference` to its name.

A named union or enumeration is described by `Schema.Named`, whose definition is `Schema.NamedUnion` or `Schema.Enum`. Function parameter names are positional (`parameter1`, `parameter2`, …): two function types that differ only by these names are the same type.

## `TypeFromSchema<Schema>: Type`

The inverse: a type function that builds a type from a schema known at compile time. A `Schema.Named` gives a type distinct from every other one, like any named type; applying the same declaration to equal schemas gives the same type, so builds stay deterministic. An `Errors` type can't be rebuilt: declare the errors of a program. Combined with `@typeToSchema` and an ordinary function called at compile time, it lets you transform types programmatically.

```fa
type SchemaError = Errors {
	Unsupported = { message: String }
}

function capitalizeSecondLetter = (
	text: String
): String throws IndexError =>
	try "{text[0]}{text[1].toUpperCase()}{text[2..]}"

function capitalizeLiterals = (
	schema: Schema
): Schema throws SchemaError | IndexError => when schema is {
	Schema.StringLiteral as { value } => Schema.StringLiteral {
		value = try capitalizeSecondLetter(value)
	}
	Schema.Union as { items } => Schema.Union {
		items = try items.map(capitalizeLiterals)
	}
	else => throw SchemaError.Unsupported {
		message = "Only string literals are supported"
	}
}

type CapitalizeSecondLetter<Input> = TypeFromSchema<@capitalizeLiterals(@typeToSchema(Input))>

type Shouted = CapitalizeSecondLetter<"hello" | "world">
-- Shouted is "hEllo" | "wOrld"
```

`@capitalizeLiterals(...)` calls the function at compile time. If it throws, the error is reported as a compile error at the place where the type function was applied:

```fa
type Invalid = CapitalizeSecondLetter<Integer>
-- compile error: Only string literals are supported
```

## Keeping type information at runtime

Fa erases types when it compiles. If you need to know at runtime which member of a union a value holds, the union itself carries that information, so `is` and `when` work without any reflection:

```fa
function describe = (value: String | Integer) => when value is {
	String => "a string"
	Integer => "an integer"
}

console.log(describe(1), describe("Fa")) -- an integer a string
```

This works because the members of a union are always [distinguishable at runtime](/types/unions#members-must-be-distinguishable): by their kind of value, by their literal values, by their fields, or by the name of a named union member. On a value that is not a union, there is nothing to test at runtime: `is` with a type is decided while compiling.

Reflection is only needed when you want the *shape* of a type as data: for schema validation, serialization, or generating a form from a type. For that, use `@typeToSchema`.

A `Schema.StringLiteral` made at runtime is ordinary data and may carry any `String`. At compile time, no text can hold a lone surrogate: a literal type is well formed.

## Stored links in reflection

A schema describes the data of a type, so it leaves out the two sides of a [relation](/advanced/relations). The rest of this section is planned, for explicit links. Reflection retains the exact symbolic owner path and the list shape of a link. It also preserves InlineArray capacity and GrowingPool/GrowingArray Index. A link is never expanded into an owned recursive field. `Schema.Reference` still means a recursive **type name**, not a pool element reference. `TypeFromSchema` rejects unresolved or escaping owner paths instead of manufacturing an unbound link.

You can build a complete immutable graph at compile time under the same rules as at runtime. Printing, equality and hashing omit link fields; to export a graph as JSON, define a separate type containing its ordinary data and node identifiers.

:::implementation
## Implementation details

### Union tests

The checker accepts distinguishable alternatives. Lowering records each test and projection in the [IR](../../design/intermediate-representation.md). The interpreter uses the selected alternative and its value. [JavaScript](../../design/javascript-output.md#unions) can use the existing representation for an anonymous union, including the kind of a collection, literal values, integer bounds and object fields.

A `Union` or `Errors` member has a distinct tag even when its payload is a literal. JavaScript assigns a number to each full tag in the program and writes it in `$t`. The payload shares that object for record members and occupies `value` for other data. A member without data has only its tag. Declarations with the same spelling in different scopes have different identities.

### Schemas

The checker [describes](../../packages/checker/src/compile_time/reflection.rs) a type with a constant of the type `Schema`, whose declaration is a [file of the library](../../packages/std/library/prelude/Schema.fa), and [rebuilds](../../packages/checker/src/compile_time/reconstruction.rs) a type from such a constant. A schema that describes no type is an error at the place that applies it: an unknown reference (`TF040`), two members with one name (`TF041`), an invalid part (`TF042`) or an unknown collection (`TF043`).

### Link metadata and constants at level 7

Generated serializers and worker codecs will need the storage kind, owner path, capacity and index of each field even after generic specialization. Resolve symbolic owner and element identities when loading a graph constant. In JavaScript, create the target objects before connecting them. Validate closed bindings before choosing a layout and keep recursive type references distinct from links.

:::
