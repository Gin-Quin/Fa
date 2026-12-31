# JSON

`Json`, from `std.json`, writes a value as JSON text and reads a JSON text into the type that you expect.

```fa
use { Json } = std.json

type Person = { name: String, age: Integer where self >= 0, email: String? }

function describe = (text: String): String => {
	let person: Person = Json.parse(text) catch error => return error.message
	Json.stringify(person)
}

console.log(describe("{{\"name\": \"Ada\", \"age\": 36}}")) -- {"name":"Ada","age":36}
console.log(describe("{{\"name\": \"Ada\", \"age\": -1}}")) -- expected an integer from 0, found -1 (`age`, line 1, column 24)
```

The compiler writes the code that reads and writes each type. There is no schema to declare, nothing to register, and a type that JSON can't hold is a compile error (`JSON001`).

## Reading

`Json.parse<Value>(text)` takes a `String` or [`Bytes`](/values/bytes), which it reads without building a string first. `Value` comes from the type expected around the call. Write it when there is none: `Json.parse<Person>(text)`.

The text must be valid JSON, and its value must fit the type, with its bounds and its literals. Otherwise `Json.parse` throws a `JsonError`:

| Field | Content |
| --- | --- |
| `message: String` | what was expected and what was found, with the place, the line and the column |
| `path: String` | the place of the value, like `users[2].name`. It is empty for the whole text |

For an object:

- a missing field receives its [default value](/types/declaring-types#creating-values-of-a-type), new for each object;
- without a default, a missing field is `none` when its type allows it, and an error otherwise;
- a field that the type doesn't have is ignored;
- when a name comes twice, the last value counts.

A text nests at most 1,000 arrays and objects inside one another.

## Writing

`Json.stringify(value)` gives a text without spaces. The fields of an object keep the order of their declaration, and a field whose value is `none` is left out. Reading the text again with the same type gives an equal value, except for the numbers that JSON doesn't have.

## How each type is written

| Fa | JSON |
| --- | --- |
| `Boolean`, `String`, integers, `BigInt`, `Float`, `Float32` | a boolean, a string or a number |
| `none` | `null` |
| `Float.nan` and the infinities | `null`, which a `Float` can't read |
| an enumeration | the name of the member, `"green"` |
| a tuple, an array, `Bytes`, a set | an array |
| a map | an object |
| a [`Fields`](/types/fields) type | an array of paths, `["read","files.write"]` |
| an object | an object, without its private fields and its methods |
| a [named union](/types/unions#named-unions) | an object with the name of the member under `"type"` |

The compiler refuses functions, tasks, percentages, subscriptions and the types that [destroy something](/advanced/memory-management#lifetimes-and-destruction). Convert a percentage to a number, so that the reader of the text knows its scale.

### Numbers

An integer type reads every number whose value is an integer that it holds: `25`, `2.5e1` and `25.0` are the same. A `BigInt` only reads digits. A `Float` rounds to the closest value, and a number that is too large gives an infinity.

`Integer` has [the range of the target](/values/numbers). A 64-bit identifier needs `Int64` or a `String` to be read the same everywhere.

### Maps

The keys of a map are strings, enumerations or integers, since JSON names the entries of an object with text. An integer key is written as its digits, and read from nothing else: `{"1":"one"}`.

### Unions

The members of a named union say their name:

```fa
use { Json } = std.json

type Shape = Union {
	Circle = { radius: Integer }
	Label = String
	Point
}

let shapes = [Shape.Circle { radius = 1 }, Shape.Label("here"), Shape.Point]
console.log(Json.stringify(shapes))
-- [{"type":"Circle","radius":1},{"type":"Label","value":"here"},{"type":"Point"}]
```

Data that is not an object goes under `"value"`. So does an object with a field `type` of its own. A [literal member](/types/unions#named-unions) is written as itself.

A union without names is written as its value. When it is read, the kind of the value chooses the member. Between objects, the literals and the required fields choose:

```fa
use { Json } = std.json

type Event = { kind: "move", x: Integer } | { kind: "say", text: String }

let event: Event = try Json.parse("{{\"kind\": \"say\", \"text\": \"hello\"}}")
if event.kind is "say" { console.log(event.text) } -- hello
```

A field whose literal tells two objects apart must be in the text, even when it has a default.

The compiler refuses to read a union whose members can have the same text, because a value would not always come back as it was: `Float | Int64`, an enumeration and `String`, or a map and an object. Use a named union there.

## While compiling

`Json.parse` and `Json.stringify` are pure, so [the compiler can run them](/advanced/metaprogramming#compile-time-function-calls). `@parseJson` is shorter, needs no import, and can find the type in the text:

```fa
static settings = @parseJson("{{\"port\": 8080, \"debug\": false}}")
console.log(settings.port + 1) -- 8081

type Server = { port: Integer, host: String = "localhost" }
static server: Server = @parseJson("{{\"port\": 80}}")
console.log(server) -- { port = 80, host = "localhost" }
```

The usual text is that of a file: `@parseJson(@readFile("settings.json"))`. A text that isn't valid is a compile error.

Without an expected type:

- a number written without `.` nor `e` is an `Integer` when it fits, and a `Float` otherwise;
- the values of an array have one type: a union when they are of several kinds, and one object type for all its objects, where a field that some of them leave out can be `none`;
- the name of a field must be a name of Fa and not one of its words, like `in`, and an array must have an item. Otherwise, write the type of the constant.

## Text and surrogates

A `String` can hold half of a surrogate pair, which has no UTF-8 encoding. `Json.stringify` writes it as an escape, `\ud83d`, so the text is always valid. `Json.parse` gives the same half back, and joins two halves that follow each other. A half that stands in the text to read without an escape is not valid JSON: it becomes `�`, as with [`toUtf8()`](/values/bytes#text-and-bytes).

:::implementation
## Implementation details

- [`std.json`](../../packages/std/library/json/) is written in Fa, and is the same code for every target and while compiling.
- The compiler [writes a function in Fa](../../design/derived-code.md) for each shape of type, which calls the reader and the writer of the library.
- `@parseJson` calls `schemaOf` to describe the type of the text, then `Json.parse` with [`TypeFromSchema`](/types/types-at-runtime).
:::
