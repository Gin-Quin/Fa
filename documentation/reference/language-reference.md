# Language reference

The whole language on one page. Each section links to the page that explains it.

## Lexical

| | |
| --- | --- |
| Inline comment | `-- comment` |
| Block comment | `--- ... ---` |
| Documentation | any comment directly above a declaration |
| Statement separator | newline (no semicolons) |
| String | double quotes only: `"Hello"` |
| Text of several lines | a closing quote alone on its line gives the margin that each line loses ([rules](/values/strings#texts-of-several-lines)) |
| Interpolation | `"Hello {name}"`, literal braces `{{ }}` |
| Number literals | `42`, `12.5`, `1.5e9`, `1_000_000`, `0b1010`, `0o17`, `0xFF`, `12n`, `0xFFn`, `50%`, `12.5%` (prefixes and exponent in lowercase) |
| Private member | `#name` |
| Compile-time operation | `@name(...)` |
| Naming | `camelCase` values, `PascalCase` types |

Naming is a convention, with one exception: in the parameters of a generic declaration, a capitalized parameter is a type parameter and a lowercase parameter is a compile-time value parameter (see [generics](#generics)).

See [syntax basics](/getting-started/syntax-basics).

## Declarations

Every declaration is `<keyword> <name>[: <type>] = <value>`. A type declares its generic parameters after its name (`type Pair<Left, Right> = ...`), a function at the start of its signature (`function first = <Item>(items: Array<Item>) => ...`). `reuse` and the `export` forms are statements outside this shape.

```fa
let total = 1                              -- deeply immutable
mutable count = 0                          -- mutable
use address = user.address                 -- alias, no copy
mutable use best = players[0]              -- alias that can designate another element
static version = @readFile("version.txt")  -- compile-time value, used plainly: `version`
function add = (a: Integer, b: Integer): Integer => a + b
type Point = { x: Integer, y: Integer }
namespace utils = { ... }
state score = 0
derived doubled = score * 2
export = total
```

- A bare `name = value` assigns an existing `mutable` value. Assigning to an undeclared name is an error.
- A module-level value (declared at the top of a module, or as a namespace member) lives as long as the program, at a stable address. Unlike a parameter, a `mutable` one can be replaced, even if it is a primitive. A function that modifies it declares it in its effects (`mutates people.size`).
- Inner scopes can shadow outer names except the [module path prefixes](#modules). Redeclaring a name in the same scope is an error, except for an invalidated (or maybe invalidated) `use` reference, which is declared again. A redeclaration inside an inner block only lasts until the end of that block. The right-hand side of a declaration never sees the name being declared.
- An unannotated binding has the widened type of its value (`let x = 42` is an `Integer`, `let s = "ready"` a `String`); the compiler also keeps what it knows about the value (its exact literal, its range, its narrowed member) until the place is mutated. An annotated binding has the annotated type. `static` values keep their literal type.
- A `use` alias designates the same place for its whole life. A `mutable use` alias can be moved to another place of the same type with `reuse best = player`: `reuse` is a statement, not a declaration, and `=` still writes into the designated value. A `mutable use` is moved with `reuse` after an invalidation, instead of being declared again.
- Every value is destroyed at the end of its scope. `use` only creates an alias: it never copies, and it does not change when the value is destroyed.
- `use` can alias a namespace or a [module path](#modules). For references into values it takes a place (`use a = user.address`) or a call that returns a reference (`use p = people.add(...)`, `use s = scores.get("ana")`, an optional reference). Any other expression is an error (`use x = 5`). `use` on a place that holds a reference designates its target, not the field: `use next = node.next` is not changed by a later write to `node.next`.

See [declaring values](/values/declaring-values).

### Destructuring

```fa
let { a, b as c, d = 4, nested { e } } = object  -- rename with `as`, default with `=`
mutable { a } = object
use { a } = object                               -- aliases
let [first, second] = array
let (number, name) = tuple
use { format as display } = utils                -- local namespace member
```

Destructuring also works in loops (`for { name, age } in people`) and in parameters (`({ x, y }: Point)`).

See [destructuring](/operations/destructuring).

## Types

```
Boolean  String  Bytes
Integer  Float  BigInt  Percentage  Byte
Int8  Int16  Int32  Int64  Int128  UInt8  UInt16  UInt32  UInt64  UInt128  Float32  Float64
None  Never  Void
Array<T>  Set<T>  Map<K, V>  Pool<T>  Columnar<T>  OrderedColumnar<T>
GrowingArray<T>  GrowingSet<T>  GrowingMap<K, V>  GrowingPool<T>  GrowingColumnar<T>
Tuple<A, B>  Range  Task<T>  Optional<T>  T?
(name: String) => Boolean  (message: String) => Void
```

- `Integer` has the range and native storage of `Int64` (two types, not interchangeable inside collections), and `Float` is `Float64`; `Byte` is `UInt8`. A `Float32` is accepted where a `Float` is expected, but arithmetic, comparisons and equality never mix the two. `T?` is `Optional<T>`, which is `T | None`, and `T??` is `T?`.
- Every integer type is a range of `Integer` values with a storage width: `Int8` is `Integer where self is in -128..=127` stored in 8 bits.
- A `String` is a sequence of UTF-16 code units on every target, exactly like a JavaScript string: `length`, `text[i]` (a `String` of length 1), slices, `indexOf` and `<` work on code units. `for character in text` visits the code points, `text.characters()` gives the grapheme clusters, and there is no character type.
- `Bytes` is a fixed-length sequence of bytes (a `Uint8Array` on JavaScript). `text.toUtf8()` encodes a string, `String.fromUtf8(bytes)` decodes one (`throws Utf8Error`), and `text.utf8Length()` counts the bytes without encoding. Input and output give and take `Bytes`; their `Text` variants (`File.readText`) decode UTF-8.
- `String.from(text, capacity = n)`, the `capacity` property (in bytes natively) and `reserve(additional)` (`mutates self`) manage the room of a growing string.
- `let middle = text[1..3]` copies the code units; `use middle = text[1..3]` is a slice of type `String in text`, a reference into the string, invalidated by any mutation of the string.
- Only data has a text: interpolating or printing a function, a `Task` or a built-in owner or handle (channel, mutex, atomic, subscription, worker, socket, pointer) is an error (`E-STR-12`; `await` a task to print its result); inside a printed value each shows as `<function>`, `<Task>`, `<shared>`…, never its state.
- `Void` is the type of "no value": the return type of a function that returns nothing, also usable as a type argument (`Task<Void>`). It can't be bound with `let`, and it is not `None`.
- `Never` is the bottom type: the type of `throw`, `return`, `break`, `continue`, of a `loop` without `break` and of a call to a function returning `Never`.
- There is no `Any` type: use generics or unions.
- `Type<value>` is the inferred type of a value, without what the compiler knows about its value; `value` is not evaluated. For a parameter (and a `use` alias or a loop variable), it is the type of what it designates: `(human: Human): Type<human>` returns the caller's full type.

Declaring types:

```fa
type Point = { x: Integer, y: Integer }
type Color = Enum { red, green, blue }
type Permissions = Fields { read, write, admin }
type Shape = Union { Circle = { radius: Float }, Square = { side: Float }, Point }
type ApiError = Errors { NotFound = { id: String }, Timeout }
```

There are no `enum`, `union`, `errors` or `fields` keywords: `Enum`, `Union`, `Errors`, `Fields` and `CStruct` (the layout of a C `struct`, see [foreign code](#foreign-code)) are type constructors used with `type`. A bare member (`Point` in `Shape`, `Timeout`) carries no data; a member whose data is not an object is built with parentheses (`UserId.User(12)`). Named unions, their members and enumerations are nominal; `Fields` types are structural. Enumerations are not ordered and have no arithmetic: compare `Integer(a) < Integer(b)`.

A type annotation is a **constraint**: `value: Type` means that `value` satisfies `Type`. Typing is [structural](/advanced/structural-typing):

- A value with more fields is accepted where fewer are expected. A parameter or a `use` alias sees it through the declared type, without copying; a copy annotated with the narrower type (`let human: Human = hero`) drops the extra fields.
- An object literal can't have fields that the expected type lacks.
- A parameter keeps the type of its argument, `Type<parameter>`: an unannotated copy of it keeps every field, and `(human: Human): Type<human>` returns the caller's full type.
- A function that mutates a parameter only receives a value whose written fields have exactly the declared types. A collection of supersets (`Array<Hero>` for `Array<Human>`) is accepted only by a parameter that is not mutated; otherwise the function must be generic. `Set` elements and `Map` keys never accept supersets.
- Compatibility compares public data fields. Inferred unions retain written alternatives with different methods or destructors even when their fields match; actual members select their method/finalizer. Methods and defaults resolve statically, from the type written at the use site. A type with `#private` fields is nominal.
- Every union exposes compatible common fields/methods without narrowing. A common method has identical parameter names and types; results and effects are unions of those of the alternatives, and the actual alternative supplies the method and destructor. Otherwise narrow first; the diagnostic names the missing member or signature difference.
- An anonymous union must be discriminable at runtime: its members are different kinds of values (number, string, boolean, `none`, collection, object), or objects that differ by a required field or a literal field. Different written methods or destructors also preserve distinguishable written alternatives despite equal fields. Otherwise, use a named `Union`, whose members carry a tag.

Type operations:

| Operation | Meaning |
| --- | --- |
| `A \| B` | union |
| `T?` | optional (`T \| None`) |
| `{ ...User, permissions: Permissions }` | composition by spread (order matters, conflicting field types are an error) |
| `Shape - Shape.Point` | removes members from a union |
| `Pick<User, { name, address { city } }>` | keeps the keys of a key set (nested keys allowed) |
| `Omit<User, { password }>` | removes the keys of a key set |
| `Keys<User>`, `DeepKeys<User>`, `KeyType<Map<String, User>>` | the key set of an object type, and the key type of a map |

A type cannot contain itself directly (its size would be infinite). Recursion through a named declaration and a union, an optional (`T?`) or a collection is allowed: the recursive values are stored on the heap automatically, and each value owns its children. Polymorphic recursion (`List<T> = { tail: List<Array<T>>? }`) is an error.

See [declaring types](/types/declaring-types), [enumerations](/types/enumerations), [unions](/types/unions), [fields](/types/fields), [type operations](/types/operations).

### Numbers

```fa
let count = 42                                -- Integer
let ratio = 12.5                              -- Float
let big = 12n                                 -- BigInt
let half = 50%                                -- Percentage
let score: Integer where self is in 0..=100 = 87   -- ranged integer
let precise: Float = 3                        -- literals adapt to the expected type
let scaled = Float(count) * ratio             -- conversions are explicit calls
```

- Integers are compared by range: an integer value is accepted wherever its range fits the expected one (`let c: Int16 = a + b` with `Int8` operands), with no conversion. A narrower range needs a conversion call (`Int8(x)`). Conversions between `Integer`, `Float`, `BigInt` and `Percentage` are always explicit. `as` never converts. An arithmetic expression is exact: only its result is checked, where it goes; any other value must be proven to fit, or converted. Integer equality compares exact values across widths.
- A ranged integer is an integer type with a condition on its value, called `self`: `type Month = Integer where self is in 1..=12`, `Integer where self != 0`. The condition joins comparisons, `is in` ranges and `is` alternatives of `self` with constants (literals, generic value parameters, `static` values) using `and`, `or`, `not`. It is checked at compile time and never at runtime: a value must be proven, by its type or by a test such as `if input is Month`. The condition extends to the end of the type, so a limited type goes in parentheses inside another one, before `?` and as a function result: `(): (Integer where self >= 0) => 0`. Without parentheses, `where` after a result is a precondition.
- Prefer `Integer where self >= 0` to an unsigned type for a non-negative value.
- Overflow: a certain overflow (like a divisor proven zero or an index proven out of bounds) is a compile error, an impossible one generates no check, a possible one is checked at runtime and stops the program in development builds (`fa run`, `fa test`, `fa develop`), and wraps around in release builds (`fa build`), like Rust; `overflowChecks` in the build options changes the default. Explicit variants: `wrappingAdd`, `saturatingAdd`, `checkedAdd` (and `Sub`, `Mul`, `Pow`); `checked*` methods `throws ArithmeticError`.
- An integer divisor must be provably non-zero (a literal, a ranged type, or narrowed with `if divisor != 0`); otherwise `//` and `%%` `throws DivisionByZero`. Floats follow IEEE 754: `/` never throws, `NaN == NaN` is false.
- Index and divisor proofs follow fixed rules (ranges of types and narrowing, loop bounds, `index < collection.length` guards): what they don't prove needs `try`. See [ranges and proofs](/values/numbers).
- On JavaScript targets, an `Integer` is a JavaScript number and its overflow check uses `Integer.jsMaxSafeInteger` (2^53 − 1): the program stops rather than losing precision. `Int64`, `UInt64`, the 128-bit types and `BigInt` are JavaScript `BigInt`s. A certain overflow of 2^53 − 1 is the one compile error that depends on the target.
- Constants: `Int8.minValue`, `Integer.maxValue` (on every integer type), `Float.maxValue`, `Float.infinity`, `Float.nan`, `Float.epsilon`, `Integer.jsMaxSafeInteger`.

See [numbers](/values/numbers).

### Objects and collections

```fa
let point: Point = { x = 1, y = 2 }          -- typed by context
let other = Point { x = 1, y = 2 }           -- no context
let precise = Point<Float> { x = 1, y = 2 }  -- generic type

let numbers: Set<Integer> = [1, 2, 3]
let ages: Map<String, Integer> = [("Ana", 30), ("Bao", 25)]
mutable humans: Pool<Human> = []
let unique = Set.from([1, 2, 2])
mutable buffer = Array<Integer>.from([], capacity = 1000)
buffer.reserve(500)        -- room for 500 more items

let last = items[-1]       -- negative index
let middle = items[1..4]   -- slice (a copy)
let maybe = items.get(10)  -- optional
```

- There are no positional constructors: always `Point { x = 1, y = 2 }`. Writing the type twice is a warning. `{ id }` is short for `{ id = id }`.
- In expression position, braces are an object, except after `=>`, `if`, `else`, `do`, `loop`, `for`, `while`, `watch`, `test` and `namespace`, where they open a block. A lambda body `=> { ... }` is a block: return an object with its type name, `=> Point { x = 1, y = 2 }`. Where a key set is expected (`Pick<User, { name }>`), braces are a key set. Anonymous objects contain only data and function pointers.
- A list literal takes the collection the context expects; where a union is expected, its array member, else its only collection (several collections without an array: `CL026`, write `Set.from([…])`).
- In a list literal, an `if` without an `else` adds its value or nothing, and a `for` adds the value of its body at each round. They nest, and a block can end with `...list`. See [items chosen with `if` and `for`](/collections/arrays#items-chosen-with-if-and-for).
- Indexing that the compiler cannot prove `throws IndexError`; an unproven map key `throws KeyNotFound`. `.get(index)` and `.get(key)` return an optional.
- `Set` and `GrowingSet` always use their item's standard hashing and equality; `key =` is `FN023`, and separate keys use `Map`. Every growable collection takes `capacity` in `from`, and has a read-only `capacity` property and `reserve(additional)`; on JavaScript, `reserve` does nothing and `capacity` is the `length` or `size`.
- Methods: `length` (a property: `size` for the collections without positions, `Set`, `Map`, `Pool` and `Columnar`), `includes`, `delete`, `take` (returns the removed element; an optional on `Set` and `Map`), `deleteWhere`, `sort()` (a copy, stable) and `sortInPlace()`, `reverse()` and `reverseInPlace()`, `pop()` (an optional), `getOrInsert`, `sum()`. `Set.delete` and `Map.delete` return whether something was removed. `find` returns an optional reference, which `let` copies.
- A comparator returns a number whose sign gives the order: `sort((a, b) => b - a)`. Its difference is exact, so it also orders unsigned numbers. Callbacks receive `(item, index)` on the collections with positions, `(item)` on the others, `(key, value)` on maps. `filter` keeps the kind of collection; `map` returns an `Array` (a `Map` on maps).
- `PriorityQueue<Item>`, from `std.collections`, gives its smallest item first: `add(item)`, `first()`, `takeFirst()` and `size`. Items without an order of their own need `{ compare = (first, second) => … }`; equal items leave in the order of their arrival. `add` keeps the item itself: give `copy item` to use yours afterwards. See [priority queues](/collections/priority-queues).
- Chained methods (`filter`, `map`, `reduce`...) run step by step, as in JavaScript; the compiler fuses a chain into one pass when its callbacks are pure. `values()`, or `keys()` of a map, runs the rest of the chain element by element: `items.values().filter(f).firstValues(3).toArray()`. The steps are `map`, `filter` and `firstValues(count = 1)`. The chain ends in the same expression with `toArray()`, `reduce`, `find`, `some`, `every` or a `for`: an iterator can't be kept (`CL030`).
- `pool.add({ … })` builds the element directly in the collection and returns a reference: bind it with `use`, since `let` would copy it.

See [objects](/values/objects), [arrays](/collections/arrays).

## Generics

A type declares generic parameters after its name; a function declares them at the start of its value, before its runtime parameters:

```fa
type Pair<First, Second> = { first: First, second: Second }
type Point<NumberType: Integer | Float> = { x: NumberType, y: NumberType }
type Matrix<Element, rows: Integer, columns: Integer> = { ... }
type Collection<Item, Index = Integer> = { ... }

function first = <Item>(items: Array<Item>): Item? => items.get(0)
function sum = <Value: Integer | Float>(values: Array<Value>): Value => ...
```

Generic parameters and arguments are written between angle brackets; parentheses are only calls and conversions:

```fa
Array<Integer>
Map<String, User>
(Integer where self is in 0..=200)
Matrix<Float, 4, 4>

first([1, 2, 3])                -- `Item` is inferred as `Integer`
sum<Float>([1, 2, 3])           -- explicit
Point<Float> { x = 1, y = 2 }
Set<Float>.from([1, 2])
```

- A **capitalized** parameter is a type parameter; a **lowercase** parameter is a compile-time value parameter. No `@` on compile-time parameters.
- Constraints use `:`. A union means "one of these types"; an object type means "has at least these fields".
- Parameters can have defaults: `Index = Integer`.
- Generic arguments are inferred from the arguments and from the expected type. An ambiguity is an error. Compile-time value parameters are never inferred.
- Explicit generic arguments come before the call: `repeatText<3>("ab")`, `sum<Float>([1, 2])`, `makeAdder<Float>(5)(3)`. A built-in scalar type called with parentheses converts (`Int8(x)`).
- `<` followed by whitespace (space, tab, line break) is the comparison operator; any other `<` opens a generic list. Inside an open generic list, `>` closes it; outside, `>` is the comparison operator. A comparison inside a generic list goes in parentheses (`Choose<(count > 255), UInt16, UInt8>`, `Array<(Integer where self >= 0)>`), which suspend the list until they close. `<=`, `>=`, `=>` and `->` are separate tokens, never generic brackets (`Pool<people->bestFriend>`). So `count<limit` is not a comparison: write `count < limit`.
- A generic function type is permitted only as a parameter type of a declaration written with `function` (methods included). Pass a named function, a literal lambda, or a caller's such parameter; stored/returned generic function values, fields, collection elements, lambda parameters and nested function-type parameters are `GN030`. Generic copy/effect conditions are inferred and checked at instantiation (`MEM003`/`MEM004`); no `Copyable` bound is written.
- A generic body is checked once, against the constraints; a union constraint binds the parameter to exactly one member. Only `@for`, `@if` and type functions are checked after substitution. A method called on a type parameter resolves on the actual type, and a constraint can require a method; a type that requires a method is only a constraint, an alias's right side or a spread, never the type of a value (`GN019`).
- Deliberately left out: specialisation and overloading, higher-kinded types, variance annotations, implicit conversions to satisfy a constraint, overload resolution on the return type.

See [generics](/types/generics).

## Operators

### Arithmetic

| | | | |
| --- | --- | --- | --- |
| `+` add | `-` subtract | `*` multiply | `**` power (right-associative) |
| `/` divide (always a `Float`) | `//` floor division (an `Integer`) | `%%` remainder (floor-based) | `50%`, `(x + y)%` percentage |

Compound assignment: `+=` `-=` `*=` `**=` `/=` `//=` `%%=`, and `.=` to assign several fields of a `mutable` object at once (`settings .= { port = 8080, secure = true }`, shallow: every value is evaluated first, then the fields are assigned in order, and only these fields are mutated). Assignments don't chain: `a = b = c` is an error.

`%` is only the percentage suffix. Bitwise operations are methods: `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft`, `shiftRight`.

### Comparison and logic

| | |
| --- | --- |
| `==` `!=` | deep structural equality of the data fields (sets, pools and maps compare without order; relation and private fields are not compared; values containing functions can't be compared) |
| `is` `is not` | pattern, type or literal match, with narrowing: `value is Animal`, `status is "ready"`, `answer is "y" \| "yes"` |
| `is in` `is not in` | membership in a collection or a range: `id is in allowed`, `score is in 0..60`, `count is in 1 \| 5..10`. A range written in place narrows the value. |
| `<` `<=` `>` `>=` | ordering, chainable: `0 < x <= 100` evaluates each operand once; `<` is followed by whitespace (otherwise it opens a [generic list](#generics)) |
| `and` `or` | short-circuiting; `and` binds tighter than `or` |
| `not` | negation, binds tighter than `and`: `not a and b` is `(not a) and b` |

There is no truthiness: `if`, `while`, `and`, `or` and `not` only accept a `Boolean`. Optionals are checked with `is none` and `is not none`. Identity is not observable, except that a copy of a [shared value](/advanced/concurrency#shared-values) (a mutex, an atomic, a channel) designates the same value.

`is`, `is not`, and `==` or `!=` against a literal, a `static` value or `none`, narrow the type of local values, parameters and immutable field paths of them; the narrowing ends with an assignment of the place or a call that may replace it (mutating the narrowed value itself, like `items.push(1)`, keeps it). `is <Type>` narrows a union, and comparing a discriminant field (`shape.kind == "circle"`) narrows a union of objects; on any other value `is <Type>` is decided at compile time. See [narrowing](/control-flow/conditionals#narrowing).

### Other

| | |
| --- | --- |
| `?.` | safe access on an optional (short-circuits the whole chain on its right) |
| `??` | fallback for an optional: `user?.name ?? "anonymous"` (never for errors) |
| `then` | function composition: `parse then validate then save` |
| `with` | partial application: `xyz with (y = 0)` |
| `..` `..=` | range, exclusive / inclusive: `a..b`, `a..=b`, `a..`, `..b`, `..=b`, `..` |
| `...` | spread, variadic parameter |
| `->` | reverse side of a relation: `collection->field`, as in `Pool<people->bestFriend>`; optional when the target is in a growing pool |
| `as` | gives a name (destructuring, `when` bindings); never converts |
| `try` `catch` | propagate or handle an error |
| `await` `start` | wait for or start an asynchronous call |
| `@` | compile-time operation |

### Precedence

From the tightest to the loosest:

1. access, call and partial application: `.` `?.` `()` `[]` `with`
2. postfix: `%`
3. prefix: `-`
4. `**` (right-associative)
5. `*` `/` `//` `%%`
6. `+` `-`
7. ranges: `..` `..=`
8. comparisons: `<` `<=` `>` `>=`
9. `==` `!=` `is` `is not` `is in` `is not in`
10. `not`
11. `and`
12. `or`
13. `??`
14. `then`
15. `try`, `await`, `start`: they cover the whole expression on their right, up to a `catch`
16. `catch`: its handler extends as far right as possible, and it covers every failing call of its left operand
17. `return`, `throw`, `break`: they cover everything on their right
18. assignments: `=`, `+=` and the other compound assignments, `.=`

`try` and `catch` on the same expression is an error. In `when` patterns, `|` is the loosest, and `as` applies to the whole alternative.

See [arithmetic](/operations/arithmetic), [logical](/operations/logical).

## Control flow

```fa
if condition { } else if other { } else { }

let value = if condition { 1 } else { 2 }  -- expression: `else` required

let grade = when score is {
	90..=100 => "A"
	60..90 => "B"
	else => "C"
}

let kind = when letter is {
	"a" | "e" | "i" | "o" | "u" => "vowel"
	else => "consonant"
}

let area = when shape is {
	Shape.Circle as { radius } => 3.14159 * radius * radius
	Shape.Square as square => square.side * square.side
	Shape.Point => 0.0
}
```

- `when` branches match literals, types, ranges and alternatives (`|`), with `else =>` as the fallback. Union members are always qualified (`Shape.Circle`, `ApiError.NotFound`). Bindings use `as`: `as circle`, `as { radius }`, `as (a, b)`.
- `when` is exhaustive. There are no guards: put an `if` inside the branch. There is no `when` without a subject.
- Without an expected type, the type of an `if` or `when` expression is the union of the widened types of its branches; a literal branch first adapts to the type of the others (`if c { a } else { 1 }` with `a: Int8` is an `Int8`).

```fa
for item in items { }
for item, index in items { }        -- `index` for `Array`, `GrowingArray`, `OrderedColumnar` and `String`
for { name, age } in people { }
for (key, value) in map { }
for index in 0..10 { }
for 1..10 { }                        -- no binding
for parallel item in items { }
for parallel(threads = 2) item in items { }
@for item in staticItems { }         -- unrolled at compile time

while condition { }
while let value = stack.pop() { }

loop { break }
let found = loop { break value }     -- expression

let result = do { 1 + 1 }            -- expression and scope
```

- `break` leaves the innermost loop and `continue` skips to its next iteration. There are no labeled loops. A `loop` expression has the union type of its `break` values, and `Never` without `break`.
- `return` inside a `do` block returns from the enclosing function.
- `if`, `when`, `do` and `loop` are expressions; `for` and `while` are not.
- Adding or removing elements of a collection while iterating over it is an error, including through the implied effects of a relation. At the last use of a local `Array` or `InlineArray`, a sequential `for` can [take ownership of each item](/advanced/memory-management#iteration-and-ownership). When borrowing a `mutable` collection, the loop variable is a mutable reference: writing to it writes into the collection (except for `Set` elements and `Map` keys, which are read-only).

See [conditionals](/control-flow/conditionals), [loops](/control-flow/loops), [do](/control-flow/do).

## Functions

There is one form:

```
[async] function name = [<GenericParameters>](parameters): ReturnType throws Errors requires name: Type mutates path invalidates path [where condition]… [ensures condition]… => body
```

```fa
function add = (a: Integer, b: Integer): Integer => a + b
function greet = (name: String, greeting: String = "Hello"): String => "{greeting}, {name}!"
function sum = (...values: Integer): Integer => ...
function distance = ({ x, y }: Point): Float => ...

greet("Ana", greeting = "Hi")  -- named arguments come after positional ones
sum(...numbers)

function increment = add with (b = 1)   -- partial application
function process = parse then validate  -- composition
numbers.map((x) => x + 1)               -- lambda
```

- The right side of `=` can be any function known at compile time: a lambda, an alias, a `then` composition, a `with` partial application (it binds parameters by name only), the result of a pure factory called with compile-time arguments.
- In a `then` composition, only the first step may take several parameters, and only it may mutate them.
- In a `function` declaration with a block body, the return type and every effect (`throws`, `requires`, `mutates`, `invalidates`) must be declared; a block body without a return type returns nothing, and its last value is dropped. A single-expression body infers them unless an `ensures` requires explicit effects and a written type for `result`. The last expression of a block is its value; `return` exits early.
- Lambda parameters are always parenthesized. A lambda is accepted wherever a value is expected, except as the value of a declaration: `let f = (x) => x + 1` is an error, use `function` (`function f: Comparator = (a, b) => a - b` gives it a declared type). `let f = add` copies a plain function value. `Human.describe` is a function value taking the receiver first; `human.describe` without a call is an error: write a lambda. A lambda takes its parameter types, return type and effects from the expected function type, and infers the rest from its body. It may have fewer parameters than the expected type.
- One variadic parameter at most, in last position. Through `mutates`, only its items change, not the array itself (`EFF016`).
- Parameters are immutable references. A parameter declared with `mutates` is only modified from the inside: it can't be replaced, and a parameter of a primitive type cannot be mutated.
- The compiler knows whether a function stores (lets escape) each function parameter; this is part of its interface. Passing a callback to a parameter that doesn't escape adds the callback's effects to the call: `items.map(parse)` throws what `parse` throws.
- A nonescaping closure borrows. An escaping closure owns immutable captures under the storage rules: ordinary copies, proven last-use structure moves, or explicit structure snapshots. Unique captures and `mutable use` captures are forbidden. `with` uses these capture rules and takes names from the visible signature, including function-valued fields and parameters.
- A function type declares `async` and its effects (`async (request: Request) => Response throws HttpError`, `(player: Player) => Void mutates player`), and a function can only be stored in a function type that declares all of its effects. Parameters are matched by position (effect paths are renamed accordingly), parameters are contravariant and returns covariant, and a `=> Void` type accepts any return value. Named arguments and defaults don't go through function values.
- A place passed to a `mutates` or `invalidates` parameter must not overlap another argument of the call, a requirement the callee uses, a module-level value it uses, or a reference captured by a callback argument.
- A function is **pure** when it has no `throws`, no `requires`, no `mutates` or `invalidates` outside its own locals, is not `async`, reads no module-level `mutable` or reactive value, and calls no impure platform primitive (I/O, clock, randomness, `console`). The compiler infers it. See [pure functions](/functions/defining-functions).
- Functions are hoisted at the top level and in types; inside a block, a function is visible after its declaration.

### Contracts

Types, effects and the following clauses form one [contract](/functions/contracts).

| Form | Rule |
| --- | --- |
| `where condition` | The caller proves the condition after binding arguments. The body assumes it. |
| `ensures condition` | The body proves the condition on every successful exit. The caller learns it there. `result` names a returned value. |
| `old(path)`, `new(path)` | The values of a mutable path at the entry and at a successful exit. Only `ensures` accepts them. |
| `predicate name = (parameters) => condition` | A Boolean function whose condition narrows both branches of a direct test. |

Clauses repeat in order after the effects and generate no code. With modules, a predicate can be exported with `export predicate = (parameters) => condition`. Predicate calls in executable code run normally. [Function values](/functions/contracts#passing-functions) must preserve obligations.

### Effects

| Effect | Meaning |
| --- | --- |
| `throws ErrorA \| ErrorB` | the errors the function can fail with |
| `requires name: Type` | a value the function needs from its caller's environment |
| `mutates self`, `mutates input`, `mutates self.balance`, `mutates self[index]`, `mutates self.size`, `mutates self.capacity`, `mutates players[..].score` | what the function mutates: a whole parameter, requirement or module-level value (`mutates people.size`), a field, an index given by a parameter, a field of every element (`[..]`). The place stays valid; the local references into the memory its old value owned are invalidated (none for a flat value) |
| `invalidates self[key]`, `invalidates self[index..]`, `invalidates element` | the function can remove precise elements, or shift them: the local references to one element or a range of elements are invalidated (it implies `mutates`). Paths are evaluated with the values before the call |

Paths are `root (.field | [index] | [range] | [..])*`, separated by commas; an index is a literal, a parameter, `self.length` or `self.size`, possibly plus or minus a constant. A declared effect covers its sub-paths. Calling a mutating function requires a `mutable` value. See [reference checking](/advanced/reference-checking).

### Methods

Methods are only declared inside `type` declarations:

```fa
type Counter = {
	value: Integer
	readonly name: String
	onChange: (value: Integer) => Void  -- function pointer

	function isZero = (self): Boolean => self.value == 0
	function increment = (self) mutates self => {
		self.value += 1
	}
}
```

See [defining functions](/functions/defining-functions), [function composition](/functions/function-composition).

## Errors and optionals

```fa
type ApiError = Errors { NotFound = { id: String }, Timeout }

function load = (id: String): User throws ApiError.NotFound => {
	let user = users.get(id)
	if user is none {
		throw ApiError.NotFound { id }
	}
	user
}

let user = try load(id)                   -- propagate: declare `throws ApiError.NotFound`
let user = load(id) catch error => guest  -- handle
let user = load(id) catch error => when error is {
	ApiError.NotFound => guest
}
let data = try await fetch(url)

let name: String? = none
let city = user?.address?.city ?? "unknown"

if name is none { }
if name is not none { }                   -- narrows `name` to `String`
```

- A `throw` inside `do … catch` is caught by that lexical handler; an uncaught error leaves the function. Ownership and mutable state join at the failure point, without restoring moved values. A call that can fail must be preceded by `try` or followed by `catch`.
- Errors are never part of the return type, and are never falsy. There is no `!` (only `!=`) and no postfix `?`.
- The built-in errors are `Errors` types with one member of the same name: `IndexError { index, length }`, `KeyNotFound { key }`, `DivisionByZero`, `ArithmeticError { message }`, `ParseError { input, message }`, `Utf8Error { position }` and `Cancelled`. `Error` only exposes `toString()`.
- An optional is an absence; an error is a failure. `?.` and `??` only apply to optionals.
- `try` also prefixes an assignment whose target can fail: `try scores[index] = 0`.
- A runtime check that the compiler could not prove away (an integer overflow, a failed `assert` outside tests), a stack overflow or an exhausted memory **stops the program**: `stop: <reason>` and the source location on the error output, and the exit code 101. An `assert` is always evaluated, and narrows the code after it. A stop can't be caught or thrown; in a test, it fails the test.

See [errors](/values/errors), [optionals](/values/optionals).

## Requirements

```fa
type Logger = { info: (message: String) => Void }

function greet = (name: String) requires logger: Logger => {
	logger.info("Hello, {name}!")
}

do {
	provide Logger = ConsoleLogger { }
	greet("Ana")  -- the logger is not passed at the call site
}
```

- Requirements are matched by the exact shape of their type (aliases are transparent, no subtype lookup): two named types with the same shape are the same requirement. A provided value is available from the `provide` statement to the end of its block; a nested block can provide another one. Providing a place is an alias; providing an expression owns the value until the end of the block.
- Requirements are resolved at the call site, never captured by a closure. A `watch` or a task keeps what was provided when it was created, and can't outlive the block that provided it. A `derived` can't use requirements (it would not be pure). The entry function, the top level of a standalone file and tests provide requirements; they don't declare them.
- A function that calls a function with requirements must provide them or declare them.
- A requirement can be mutated with the effect `mutates name`.
- A type whose fields are function pointers describes a service.
- Requirements cross `start`, but not worker boundaries.

See [requirements](/advanced/requirements).

## Memory

1. Ordinary values, including `String`, keep value semantics. Structures (collections including `Bytes`, recursive values, and their transitive owners) move at a proven last use; keeping both requires `copy value` (`MEM004`). A move invalidates the source and all references into it (`MEM002`). A function can move a field that it `mutates`, if it assigns the field again on every path before it ends, throws or waits.
2. `use` and ordinary or resource parameters borrow without copying. Iteration borrows unless a [loop takes its items](/advanced/memory-management#iteration-and-ownership). Task-consuming parameters transfer ownership. Resource parameters never finalize the caller's value, even when it owns a Task.
3. Where data lives is part of the type: a reference into `people` has the type `Person in people`. It is inferred for a `use`, and written in full in parameters, return types and relation fields.
4. A reference cannot outlive what it points into. After an operation that invalidates it (a mutation of what it points into, or an invalidation of its place), a local reference must be declared again before it is used (`use someone = people[0]`, `use score = scores.get("ana")`); this redeclaration is allowed in the same scope, and one inside an inner block ends with that block. There is no runtime check and no generation counter.
5. A field typed `T` or `T?` owns its stored value and follows the same copy/move rules, transitively through tuples, optionals and unions. A relation field links its target. Task/resource owners and built-in TcpListener, TcpStream and Subscription owners are unique and cannot be explicitly copied (`MEM003`); their parameters borrow except for Task-consuming calls; synchronization handles and workers share identity.
6. Values still owned at scope exit are destroyed in reverse order; a moved source is not destroyed again. `copy expression` evaluates once, returns an independent value with the operand's type, and preserves shared-handle identity. It binds after access/calls and before arithmetic. `copy` is reserved: `copy(x)` copies the parenthesized expression, `copy[0]` copies an array literal, and `copy -x` copies the negated value. Names declared as `copy` are rejected (`E-LEX-3`); after a dot, member names follow the same rules as `await`.

There is no garbage collector and no borrow checker.

```fa
mutable people: Pool<Person> = []

use ada = people.add(Person { name = "Ada" })  -- a reference: `Person in people`
let duplicate = ada                                 -- a copy
```

| Collection | Operation | Effect |
| --- | --- | --- |
| `Array` | `array[index] = value` | `mutates self[index]` |
| | `delete(index)`, `take(index)` | `invalidates self[index..]` |
| | `pop` | `invalidates self[self.length - 1]` |
| | `push`, `insert`, `deleteWhere`, `clear`, `sortInPlace`, `reverseInPlace`, `reserve` | `mutates self` |
| `Map` | `map[key] = value` | `mutates self[key], self.size` |
| | `getOrInsert` | `mutates self.size` |
| | `delete(key)`, `take(key)` | `invalidates self[key]` |
| | `deleteWhere`, `clear` | `mutates self` |
| `Set` | `add`, `delete`, `take`, `deleteWhere`, `clear`, `reserve` | `mutates self` |
| `OrderedColumnar` | `add`, `reserve` | `mutates self` |
| | `[index] = value` | `mutates self[index]` |
| | `delete(index)`, `take(index)` | `invalidates self[index..]` |
| | `pop` | `invalidates self[self.length - 1]` |
| | `deleteWhere`, `clear` | `mutates self` |
| `Pool`, `Columnar` | `add` | `mutates self.size` |
| | `delete(element)`, `take(element)` | `invalidates element` |
| | `deleteWhere`, `clear` | `mutates self` |
| `GrowingArray` | `push` | `mutates self.length` |
| | `array[index] = value` | `mutates self[index]` |
| `GrowingSet`, `GrowingMap`, `GrowingPool`, `GrowingColumnar` | `add` | `mutates self.size` |
| `GrowingMap` | `map[key] = value` | `mutates self[key], self.size` |
| `Map`, `Pool`, `Columnar` and the growing collections | `reserve` | `mutates self.capacity` |
| `String` | `reserve` | `mutates self` |

`reserve` declares `mutates self` on `Array`, `Set` and `OrderedColumnar`, and `mutates self.capacity` on every other collection, where it moves no item. An effect on `length` or `size` implies the same effect on `capacity`. See [capacity and reservation](/collections/arrays#capacity-and-reservation).

A mutation gives a new value to a place, which stays valid; it invalidates the local references into the memory the old value owned, deduced from its type: nothing for a flat value (a primitive, a union of literals, a relation reference, an object of flat fields), and the elements, string slices, union payload or recursive children otherwise. Mutating a whole collection invalidates every reference into it. An invalidation means the place itself may have disappeared, or may designate another element; it always names precise places. Both target every local reference that may designate the affected elements. The compiler keeps the exact key or index of each reference when it is known at compile time (like the range of an integer), and knows that a reference returned by `add` is distinct from every reference that existed before: the other references stay valid. The facts it uses are fixed (see [reference checking](/advanced/reference-checking)).

`push`, and the `add` of pools and columnars, take several items and spread collections: `items.push(1, ...others)`. `Pool.add`, `GrowingPool.add` and `Columnar.add` return a reference when they get one plain element, and nothing otherwise. Outside the implementation of a collection, its `length` or `size` is read-only. Mutating a collection or its length or size while iterating over it is a compile error. `invalidates element` on an element of `collection` implies `mutates collection.size`.

After branches, a reference invalidated in any branch is invalidated; loops are checked until nothing changes. To repair a reference inside a branch or a loop, use a `mutable use` and `reuse`. A reference type names a path (`Person in town.people`): at a call, the parameter names of the callee's reference types are replaced by the arguments. A function returns a reference only when its return type says `in`. Local collections of references (`Array<Person in people>`) are not allowed: use indices or a relation. The exact rules are on the [reference checking](/advanced/reference-checking) page.

A stored reference is always one side of a relation, and the other side is always declared: a direct side (a reference field) and a reverse side `collection->field`, read as "the elements of `collection` whose `field` points at me". The collection is a field of the containing type or a module-level value. Both sides are elements of stable-address collections (`Pool`, `Columnar`, `GrowingPool`, `GrowingColumnar`; never `Array`, `Set`, `Map`). A direct side is optional or a `Pool`.

```fa
type Town = {
	people: Pool<Person> = []

	type Person = {
		name: String
		bestFriend: (Person in people)?
		bestFriendOf: Pool<people->bestFriend>
	}
}
```

| Relation | Direct side | Reverse side |
| --- | --- | --- |
| one-to-many | `bestFriend: (Person in people)?` | `bestFriendOf: Pool<people->bestFriend>` |
| one-to-one | `bestFriend: (Person in people)?` | `bestFriendOf: (people->bestFriend)?` |
| many-to-many | `friends: Pool<Person in people>` | `friendOf: Pool<in people->friends>` |
| symmetric | `spouse: (people->spouse)?` | itself |
| two types | `author: (User in users)?` (in `Post`) | `articles: Pool<posts->author>` (in `User`) |

- The reverse side is read-only. A write to the direct side detaches from the previous target, writes, and attaches to the new target, in O(1). In a many-to-many relation, `add`, `delete` and `includes` search the links of the element that has fewer. One-to-one: the previous holder of the new target becomes `none`. Symmetric: `ana.spouse = bao` also sets `bao.spouse`, and detaches previous spouses.
- `mutates a.bestFriend` implies the related reverse sides, and the direct side of the previous holder for one-to-one and symmetric relations.
- Deleting an object eagerly sets to `none` (or removes from pools) every direct side that pointed at it, and removes it from the reverse sides of its targets: O(k) for k linked objects. No stale reference ever exists. These writes are implied effects of `delete`, `take`, `clear`, `deleteWhere` and of replacing the collection: they count for the iteration rule and for the overlap of arguments.
- A direct side is written only through a reference into the collection named by its reverse side, with a target of the same owner. A copy, or an element of another collection, has its relation fields set to `none` (or empty), and they are read-only. Copies keep their links only between collections copied together inside one owner.
- The pools of a relation hold links: `add(target)` and `delete(target)` return a `Boolean`, and a target is linked at most once.
- Deleting counts its implied effects: `for friend in ana.friends { town.people.delete(friend) }` is an error.
- A collection with owner fields is modified only through a path from its owner.
- An owner field (a field of the type that owns the collection, pointing into it, like a linked list's `firstChild`) has a single holder and no reverse side; it becomes `none` when its target is deleted.
- Copying an owner copies its internal relations, pointing at the copied objects. An object copied out of its collection, taken with `take` or added to another collection has no links.

See [memory management](/advanced/memory-management), [owned references](/advanced/owned-references), [relations](/advanced/relations), [reference checking](/advanced/reference-checking).

## Reactivity

```fa
state count = 0
derived doubled = count * 2

watch {
	console.log(count)
}

let subscription = watch { console.log(doubled) }
subscription.stop()
```

Dependencies are tracked automatically, at runtime. A `derived` expression must be pure; it is computed when it is read, and is always up to date. `watch` blocks run when the running code gives the thread back: before each wait and when it ends (the program, a task, a test), each at most once per change (`await Task.yield()` runs them); a watch also runs once where it is declared, so the declaring code has its effects (`mutates`); a watch can't throw, and can't write a value it reads. Reactiveness belongs to places, not types: a copy of a reactive value is a plain value, and a `derived` value is not a place (`use alias = doubled` is an error, `let alias = doubled` keeps its current value). An observer copies the other local values it reads when it is declared; a parameter is read in place, and the changes that the function makes in it are followed. A subscription can't outlive a local value that its block reads in place (`REA006`). `state` is part of a field, like `readonly`. `state` and `derived` values can't be exported.

See [reactivity](/advanced/reactivity).

## Components

Components are displayed in a page by the `web` target, and on every target by a renderer written in Fa. The renderers of the other platforms are not implemented yet.

```fa
component Counter = {
	property initial: Integer = 0

	state count = initial

	function increment = () => count += 1

	mount {
		console.log("Mounted")
	}

	render {
		Column { children = [
			Text { value = "Count: {count}" }
			Button { text = "+1", onClick = increment }
		] }
	}
}
```

- The body of a component follows the rules of the top of a module, without `self`: its functions are closures.
- An element (`Counter { initial = 5 }`) creates an instance where it is placed. An instance is not a value: it is never copied, moved nor compared, and belongs to its parent in the tree.
- A `property` is a read-only input, alive like a `derived` value given by the parent. A `mutable property` designates a mutable place of the parent, and can be written: a `state` or `mutable` value, a mutable property, or a field of one, but not an element of a collection.
- The expression of a property only computes its value, and so does a function property that gives one. A function property that gives nothing reports an event: it can change what its component declares and module values. It can be called, given to an element or to a function, but not kept elsewhere.
- `render` holds one expression. The children of an element are an ordinary property, `children`, whose type is an `Array` of elements. Conditions and loops are the `if` and `for` of every list.
- An element is a value: its type is the name of its component, or `Element` for any. It can be given to a property, bound with `let` or returned by a function, but not stored in a `mutable`, `state` or module-level value, nor compared.
- A `for` in a list of elements keeps the instances as its collection identifies its items: by position for an `Array`, by key for a `Map`, by value for a `Set`, by item for a `Pool`. `items.keyedBy((item) => item.id)` gives the `Map` of the items of an `Array`. A list computed by a call, like `map`, keeps them by position.
- A `mount` block runs once the component is on the display, a child's before its parent's, and can end with a cleanup function, which runs before the elements are removed.
- An application whose entry exports a component is displayed by the renderer of its target: `dom` on `web`, or the one named by `renderer` in `package.fa`.
- The base components and the type `Element` are in `std.ui`. `std.html.render(element)` and `std.plainText.render(element)` give a `String`, on every target.
- A component without `render` is a primitive. Each renderer implements it in one file: in the language of the platform to display (`Text.dom.js`, beside the primitive or the `render.js` of the renderer, which exports `create`, one function per property, `insert` and `remove` for children, and optionally `destroy`), or in Fa to give a value (`Text.html.fa`, which exports a function). The function of `render.fa`, in the folder of such a renderer, gives `@render(element)`. A renderer that displays can also be written in Fa: `render.fa` calls `@display(element, show)`, and the file of a primitive exports a namespace of these functions, which receive the number of the element first.

See [components](/advanced/components).

## Concurrency

```fa planned
async function fetchUser = (id: String): User throws HttpError => {
	let response = try await std.http.get("/users/{id}")
	...
}

let user = try fetchUser(id)          -- blocking
let user = try await fetchUser(id)    -- awaited, inside an async function
let task = start fetchUser(id)        -- started: a `Task<User>`
let user = try await task
task.cancel()

start do {
	-- runs in the background
}

for parallel item, index in items {
	results[index] = compute(item)    -- each iteration writes to its own index
}
```

- Async is colorless: an `async function` can be called blocking, awaited or started. Calling an async-only primitive synchronously on a target is a compile error. Without another thread, on JavaScript and WebAssembly, this includes waiting for a lock or a channel. On native, a blocking call that waits for what only a task of its own thread can give stops the program. Whether a function can be called blocking on a target is part of its interface.
- `async` is part of a function type; a lambda is async when its expected type is, and a non-async function can be stored in an async function type. `await` is only allowed in an `async function`, an async lambda, a `start do` block, a test and the top level of a standalone file. `await` takes an async call or a `Task`.
- A started function's written arguments and omitted defaults evaluate at task creation in source order; a failing default fails the `start` expression and drops earlier owned arguments. Its body begins at the starter's next `await` (or when it returns to the event loop). Inside a blocking call, on every target, `await` blocks and `start` runs eagerly to a finished task.
- A `Task<T> throws E` declares its errors like a function. Tasks are combined with `Task.all`, `Task.any` and `Task.settled`, plain functions that return a `Task`.
- Tasks are structured: a `Task` can't be copied, and leaving its scope cancels it and waits for it. Cancellation happens at the next suspension point, `cancel()` waits for the task to stop, and awaiting a task can throw `Cancelled` unless the function made it in its own flow and didn't cancel it. A `start` whose task is not kept is **detached**: it owns arguments and captures under the storage rules (explicit structure copies unless moved, unique values move in whole, no argument for a reference parameter `x: T in owner`), can't have `throws`, and the program waits for it before exiting. In a component, it belongs to the instance: it can change what the component declares, and is cancelled when the component is removed.
- A started function receives references: until its task is awaited or cancelled, the values it reads can't be modified, and the values it modifies can't be used. This covers its arguments, the values a `start do` captures and its requirements, but not the module-level values, which all the tasks share. A task can't outlive the values it uses. At each `await`, what is known about module-level mutable values is forgotten.
- Tasks run on one thread, as in JavaScript. Threads come from workers, and from `for parallel` in native executables.
- The shared types are `Mutex<T>`, `Semaphore`, `AtomicInteger`, `AtomicBoolean` and `Channel<T>`, from `std.concurrency`. Their values are handles: a copy designates the same shared value, and their methods don't declare `mutates self`, so `let` is enough and several tasks can use them at once. Only their methods reach the contents, which can't be of a unique type (`CONC021`). They have no equality, no text and no JSON, and nothing reactive follows them.
- `await mutex.lock((guard) => { guard.value += 1 })` waits for the lock, gives the value to the function for the time of the call, and gives back the result of the function. There is no `unlock`. `Semaphore { limit = 4 }` lets at most four tasks go on at once: `let _permit = await semaphore.acquire()` takes a place, and the end of the permit gives it to the next task.
- `type Stock = Worker { available: Integer … }` declares a worker. A copy of its handle designates the same worker. Its public methods with `self` are actions: call, `await` or `start` them. They run one after the other, each one to its end even while it waits, and `let` is enough to send one.
- Cancelling an action removes it before its turn. Afterwards it only ends the wait. Nothing undoes its changes. The program waits for the actions that it sent.
- What crosses to a worker, or from it, follows the storage rules: copied, moved at its last use or `copy`. Functions, tasks, subscriptions, unique values, pointers and references can't cross, nor shared values on JavaScript (`CONC024`). An action uses no module value that can change (`CONC025`) and no requirement (`CONC024`). Types of workers that could wait for each other are refused (`CONC026`), unless each wait goes through a field that nothing changes: it then leads to an older worker.
- The others can read and follow the public `state` fields of a worker that hold a number, a text, a Boolean, a member of an enumeration or a choice between them: `watch { console.log(stock.available) }`. An action shows its changes together at its end. The value can be out of date.
- `for parallel` and the functions of `std.parallel` are native only. An iteration only changes its own item, its own index of an array and shared values (`CONC023`), and it can't `break`, `return`, `await`, `start` or `watch` (`CONC022`).

See [concurrency](/advanced/concurrency).

## Metaprogramming

`@` marks compile-time operations only. Compile-time values are declared with `static`, and used plainly.

```fa
static version = @readFile("version.txt")
static routes = @readDirectory("routes")
static six = @add(2, 4)              -- a pure function called at compile time

@if std.build.target is "native" {
	...
} @else {
	...
}

@for route in routes {
	...
}

Type<value>                          -- the type of a value
@typeToString(User)
@typeToSchema(User)
@parseJson("[1, 2]")                 -- also of the text of a file
```

`@import` is planned:

```fa planned
use weather = @import("https://example.com/weather/types.fa")
```

- The [static namespaces](/architecture/configuration#configuration-at-compile-time) are `std.package`, `std.build`, `std.develop` and `std.test`. Use `std.package.version` for the package version, `std.build.target` for the current target and `std.build.builtAt` for the build start in Unix milliseconds.
- `@` is written on every compile-time call, including inside type functions and `static` values. A compile-time call is pure, except that it may throw: the error becomes a compile error. Evaluation is bounded (100 million steps per call, 256 nested type functions).
- Compile-time evaluation is deterministic: no clock, no network, no randomness. The files it reads become build dependencies. Configuration files run on the same interpreter; only dependency sources and `@import` reach the network, through the lockfile.
- `@import` is only for remote modules.

See [metaprogramming](/advanced/metaprogramming).

## Foreign code

```fa
-- sqlite3.foreign.fa
use c = std.c

export namespace = {
	type Sqlite3 = CStruct { }
	function open: (path: CString, database: Pointer<Pointer<Sqlite3>?>) => c.Int mutates database = @extern("sqlite3_open")
	function close: (database: Pointer<Sqlite3>) => c.Int = @extern("sqlite3_close")
}
```

- Only `*.foreign.fa` files can declare C functions (`@extern("symbol")`), call them, use `Pointer<T>` and `CString`, and declare `destroy` in a type. A value whose type contains `Pointer` or `CString` can't be used outside foreign files. They are the only code the compiler trusts instead of proving.
- C types: the numbers, `Boolean`, `c.Int`, `c.Long`, `c.SizeT`... (`std.c`), `Pointer<T>` (never `NULL`) and `Pointer<T>?` (`none` is `NULL`), `CString`, `CStruct { ... }` (nominal, C layout; usable in every file; copied freely by C, so it can't declare `destroy`: `FFI015`, a Fa type owns it instead), and the planned `CArray<T, n>` (its items own no storage: `FFI009`).
- For the duration of a call, an `Array<T>` is passed as a `Pointer<T>`, any other value as its address (declared with `mutates` when C writes there), a `String` as a `CString`. C must not keep these pointers.
- A structure crosses the boundary behind a pointer. Passing one by value is planned.
- `pointer.read()`, `pointer.write(value)`, `pointer.offset(count)`, `pointer.toArray(count)` and `cString.toString()` access the memory of C. Pointers have an equality, and no text.
- A type with `destroy` (and every composite owning one) is unique: assignment moves, `copy` is `MEM003`, resource parameters borrow, and `destroy` runs once on the exact written owner. A second resource requires a new instance. No field moves out from under its destructor, and no function adapter inserts a hidden copy of its result.
- A C function pointer parameter accepts a function known at compile time that captures nothing, can't throw and uses no `mutable` value of a module.
- Libraries are linked with `build.link` and `build.libraryPaths`.
- Planned: `fa bind header.h` generates a foreign file once; builds never read C headers.
- Planned: `build.cLibrary` builds the package as a C library with a generated header: the functions of a foreign file's export become `prefix_snake_case` C functions, errors become status codes.
- Rust code is used through the C ABI: a crate built as a `staticlib` with `#[unsafe(no_mangle)] pub extern "C"` functions, declared with `@extern` and linked with `build.link` and `build.libraryPaths`. There is no `rust` target.
- Targets: `native` and `bun` call C, and `wasm` will; `web` and `node` don't (a compile error).

See [foreign code](/advanced/foreign-code).

## Tests

```fa
-- math.test.fa
use { add } = folder.math

test "adds two numbers" {
	assert add(2, 3) == 5
}

namespace division = {
	test "divides evenly" {
		assert 6 // 3 == 2
	}
}

test skip "not ready yet" { }
test only "the one I am debugging" { }
```

`@test "name" { … }` runs while compiling.

```fa planned
@test "runs at compile time" {
	assert folder.math.add(2, 3) == 5
}
```

- Tests live in `*.test.fa` files, next to the code they test, and are grouped with `namespace`. A test file exports nothing. Each test starts with freshly initialized module-level values, and a test body can `await`.
- `assert` is a keyword, without parentheses.
- `fa test` fails on a `test only` when the `CI` environment variable is set or on the default Git branch.
- Tests and `@test` blocks only exist in `*.test.fa` files. The tests of a file run in order; files may run in parallel, and so may tests whose result only depends on their code. A test that passed runs again only when this code changes, or with `--all`. `@test` blocks run during `fa check` and `fa test`.
- Requirements are given to the code under test with `provide`.

See [testing](/architecture/testing).

## Modules

```fa
export = 42
export mutable: Pool<Person> = []  -- other files can modify it
export type = { ... }
export function = (x: Integer): Integer => x
export namespace = { ... }
```

```fa
-- Inside application/main.fa
use { User, validate } = folder
use { formatDate } = root.utils
use { Button as UIButton, Card } = deps.ui.components
use greet = library.greet
```

- Each module exports one entity named after its file. The same name designates the export inside that file. Standalone programs and scripts can omit the export. Tests export nothing. An exported value is deeply immutable, unless it is exported with `export mutable`. The export forms are `export =`, `export mutable`, `export type`, `export function`, `export predicate`, `export async function` and `export namespace`.
- A file name must be a valid identifier; names that differ only by case are an error.
- A bare name resolves in the file's lexical scopes, including `use` aliases and the file's own export name, then in the [prelude](/architecture/modules#prelude). Other files require an explicit path or a `use` alias. A missing member is an error. Lookup never falls back to another namespace.
- `folder` selects the current logical folder. `root` selects its source root (`library/`, `application/`, `scripts/` or a standalone entry's directory). Use `root` to reach another branch of the tree.
- `library` reaches the package library from the application and scripts. `deps` selects package dependencies by key. `std` is the standard library. Tests use the paths of their source tree.
- These five prefixes cannot be shadowed. A module alias keeps the original declaration's identity and access rights. Two entries with the same name in one namespace are an error. `root.farm` and `deps.farm` can coexist.
- Module-level values are initialized in dependency order, and destroyed in reverse order at exit; a cycle between their initializers is an error. Statements other than declarations are only allowed at the top of standalone files and scripts.
- `#name` members are private.
- `*.foreign.fa` files are named by the part before their suffix. Test files (`*.test.fa`) never introduce names.
- `application/main.fa` exports the entry function. It may be `async`, take `arguments: Array<String>` (empty on `web`; `arguments.get(0)` is the first argument) and return an exit code (`Integer`, ignored on `web`); its errors are declared with `throws`, its other effects are inferred. It can export a [component](/advanced/components#starting-an-application) instead. The top level of a standalone file or a script sees the same implicit `arguments`.
- A `mutable` member of an exported namespace can be read by every file but written only by its own file. `state`, `derived` and `static` values can't be exported, and `state` and `derived` values can't be declared in a namespace. A generic export is written `export type<First, Second> = ...` or `export function = <Item>(...) => ...`.
- `(group)` folders can appear at any level: their contents merge into the parent folder. See [name lookup](/architecture/modules#name-lookup) and the [prelude](/architecture/modules#prelude).

See [modules](/architecture/modules) for examples and the current compiler status.

### Projects

| Level | Contents |
| --- | --- |
| Standalone file | an entry file and its referenced modules under the entry file's directory |
| Package | `package.fa`, `dependencies.fa`, `library/`, `application/`, `scripts/` |
| Workspace | `workspace.fa` and `packages/` (scanned recursively) |

Configuration files are regular Fa files, executed at build time by the compile-time interpreter, that export an object of a declared type (`PackageConfiguration`, `WorkspaceConfiguration`):

```fa
-- package.fa
export = {
	name = "farm"
	version = "1.0.0"
	targets = ["web", "native"]
	entry = "application/main.fa"
}
```

```fa
-- dependencies.fa
export = {
	farm = "github:farmers/farm@4"
	shared = "../shared"
}
```

- Targets: `web`, `bun`, `node`, `native`, `wasm`. Default: `web`, `bun`, `native`.
- The workspace configuration provides defaults that packages override field by field.
- Versions: `@4`, `@4.2`, `@4.2.1`, matched against the semver Git tags of the repository. One version is chosen per repository and major version; the dependencies of a dependency are not visible. Resolved versions are locked in one `dependencies.lock` per workspace, package or standalone file, with SHA-256 content hashes.
- A configuration file uses `folder` for adjacent helpers and can reach workspace helpers through `workspace` from a package. It cannot use `deps`. A `DependencySource` is either a string or `{ source, generate }`.

See [packages](/architecture/packages), [workspaces](/architecture/workspaces), [configuration](/architecture/configuration), [dependencies](/architecture/dependencies).

### Command line

| Command | |
| --- | --- |
| `fa run [--target=...] <file.fa> [arguments...]` | compile a standalone file or a script for `bun` (or the target) and run it; everything after the file goes to the program |
| `fa new package <name>`, `fa new workspace [<name>]` | scaffold a package or a workspace |
| `fa develop [<package>] [--target=...]` | run with hot reloading |
| `fa test [<package>] [--watch] [--coverage] [--target=...]` | run the tests |
| `fa check [<file.fa> \| <package>] [--fix]` | check every file for every configured target and run the compile-time tests; `--fix` applies the fixes that need no choice to the files of the project |
| `fa format [<files>...] [--check]` | format the code |
| `fa build [<package> \| <file.fa>] [--target=...] [--output=<directory>]` | compile into `<directory>/<target>/` (`build/` by default) |
| `fa preview [<package>] [--target=...]` | run the compiled output |
| `fa update [<dependency>...]` | update the locked dependencies |
| `fa bind <header.h> [--output <file>]` | generate a foreign file from a C header |
| `fa help [<command>]`, `fa version` | help and version |

Commands exit with `0` on success and `1` on failure; `fa run` and `fa preview` exit with the program's code (its returned value or `0`, `1` for an escaped error, `101` for a stop). See [command line](/architecture/overview#command-line).

## Keywords

```
and          as           assert       async        await        break
catch        continue     copy         derived      do           else
ensures      export       false        for          function     if
in           invalidates  is           let          loop         mutable
mutates      namespace    none         not          or           parallel
provide      readonly     requires     return       reuse        start
state        static       test         then         throw        throws
true         try          type         use          watch        when
where        while        with
```

`copy` is a reserved prefix, like `await`: `copy items` copies a value. [Contracts](/functions/contracts) reserve `where` and `ensures`. They add contextual `predicate` and the special names `result`, `old` and `new` in postconditions. Contextual keywords include `skip` and `only` (after `test`), `start`, and `state` (a keyword only before a name: `let state = …` and `pool.state` stay valid). Special names: `self` (the receiver of a method) and `Self` (the type being declared). [Components](/advanced/components) add the contextual keywords `component`, `property`, `mount` and `render`.
