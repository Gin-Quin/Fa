# Destructuring

Destructuring declares several values at once from an object, an array, a tuple or a namespace. The syntax is close to TypeScript's, with `as` to rename a field and `=` for a default value.

```fa
let point = { x = 1, y = 2, z = 3 }

let { x, y } = point
```

## Declaring values

`let` binds immutable values and `mutable` binds values you can change. A pattern evaluates its source once. Each name is a separate binding, including at the top level of a module. Changing a binding leaves the source unchanged.

```fa
let point = { x = 1, y = 2, nested = { z = 3 } }
let { x, nested { z } } = point
mutable { y } = point
function show = () => console.log(x, y, z, point.y)

show() -- 1 2 3 2
y += 10
show() -- 1 12 3 2
```

Patterns work in declarations, parameters, loops, `when` bindings and [namespace aliases](#imports). The `use` keyword borrows fields and items. With `copy` you get [independent values](/advanced/memory-management#explicit-copy).

A pattern binding has the ownership of a field in the same position, including in `when`. A `use` binding borrows, an ordinary stored binding copies, and a stored structure moves at last use or requires an explicit source copy. A `mutable use` needs a separate declaration for each reference.

```fa
mutable point = { x = 1, y = 2 }
use { x, y } = point
x += y
console.log(point.x) -- 3
```

### Default values

A field default runs only when the field is missing from the source type or holds `none`. Defaults run in pattern order and can read names already bound, including names from nested patterns. The resulting binding is non-optional.

```fa
type Options = { retries: Integer?, verbose: Boolean }
let options: Options = { retries = none, verbose = true }
let { retries = 3, verbose, timeout = retries * 10 } = options
console.log(retries, verbose, timeout) -- 3 true 30
```

Here `options.retries` holds `none` and `Options` has no `timeout` field. For a union, a field available in only some alternatives is missing from the shared type. Narrow the source first to access that field.

Only object patterns in `let`, `mutable` and parameters allow defaults. A `use` alias must designate a field, and a missing array item is an indexing error. In a parameter pattern the type must declare the field (`E-DST-3`). If the field is always absent, create the value in the function body.

### Rest

`...rest` collects the remaining fields into a new object or the remaining items into a new array. Rest always owns its result, including under `use`. To get just one field, ordinary access such as `let name = person.name` suffices.

```fa
let person = { name = "Ana", age = 28, active = true }
let { name, ...details } = person
let [first, ...others] = [3, 5, 7]
console.log(name, details.age, first, others) -- Ana 28 3 [5, 7]
```

Under the ownership rules, ordinary data copies. A structure must move from an exclusive last-use owner or be explicitly copied. Write `copy` on the source to keep using it when an extracted value or the rest is a structure.

```fa
let person = { name = "Ana", age = 28 }
let items = [3, 5, 7]
let { name, ...details } = copy person
let [first, ...others] = copy items
console.log(name, details.age, first, others) -- Ana 28 3 [5, 7]
```

A pattern cannot duplicate a unique value such as a task or resource (`MEM003`). Bind the whole value and take the field directly, for example `let handle = holder.handle`.

### Renaming fields

`as` gives a new name to a field. It works in declarations, imports, parameters, loops and `when` branches.

```fa
type Point = { x: Integer, y: Integer }
function draw = ({ x as left, y as top }: Point) => {
	console.log(left, top)
}

let point = Point { x = 2, y = 3 }
let { x as first, y as second } = point
draw(point) -- 2 3
console.log(first + second) -- 5
```

`as` only names a value. To convert a value, call a function such as `Float(count)`. A colon introduces a type.

### Arrays and tuples

Use brackets for arrays and parentheses for tuples.

```fa
let array = [1, 2, 3]
let [first, second] = array

let tuple = (1, "one")
let (number, name) = tuple
```

An array pattern reads the required items by index and ignores extra items unless it has a rest binding. As with [indexing](/collections/arrays#smart-bound-checks), a pattern proven too long is a compile error. If the compiler cannot prove the length sufficient, the pattern can throw `IndexError`. Prefix the declaration with `try` or check the length first.

```fa
function firstTwo = (values: Array<Integer>): Tuple<Integer, Integer>
	throws IndexError
=> {
	try let [first, second] = values
	(first, second)
}

function show = (values: Array<Integer>) => {
	if values.length >= 2 {
		let [first, second] = values
		console.log(first, second)
	}
}
show([1, 2, 3]) -- 1 2
console.log(firstTwo([1]) catch _ => (0, 0)) -- (0, 0)
```

Only a declaration with an array pattern can take `try` before the keyword. If the initializer itself may fail, put `try` on that expression, as in `let item = try items[index]`.

A tuple pattern must name exactly as many elements as the tuple contains. It has no rest.

## When is the type written?

- Declarations and loops infer the pattern's type from the source. Write `let { x, y } = getPoint()`.
- A function parameter takes its type after the pattern, as in `({ x, y }: Point)`. For an [anonymous structure parameter](/functions/defining-functions#anonymous-structure-parameter), give each field a type, as in `({ x: Integer, y: Integer })`.
- A `when` branch names the alternative and introduces its binding with `as`, as in `Shape.Circle as { radius } =>`.

## Imports

`use` gives a shorter name to a namespace or its members. An import is an alias and leaves the original namespace accessible. A single pattern can rename members and descend through nested namespaces.

```fa
namespace math = {
	function increment = (n: Integer) => n + 1
	namespace constants = {
		let step = 2
	}
}
use { increment as inc, constants { step } } = math
console.log(inc(step), math.increment(4)) -- 3 5
```

The same syntax works inside a block. If `math` comes from a neighboring `math.fa`, use `folder.math` on the right. See [module aliases](/architecture/modules#shortening-paths-with-destructuring).

## Loops

A `for` loop can destructure objects and tuples. The names refer to the current element's parts. In a mutable collection, writing a field through its binding updates the element. Map keys and set items remain read-only.

```fa
mutable people = [{ name = "Ana", age = 29 }]
for { name as userName, age } in people {
	age += 1
	console.log(userName, age)
}

mutable scores: Map<String, Integer> = [("ana", 7)]
for (key, value) in scores {
	value += key.length
}
console.log(people[0].age, scores.get("ana")) -- 30 10
```

An array pattern can fail on any iteration. Destructure the item inside the loop body where the length can be checked. See [loops](/control-flow/loops).

## Unions

A `when` branch can name the payload or destructure it with `as`. The bindings are local to the branch.

```fa
type Shape = Union {
	Rectangle = { width: Integer, height: Integer }
	Segment = Tuple<Integer, Integer>
	Radius = Integer
}
function measure = (shape: Shape) => when shape is {
	Shape.Rectangle as { width, height } => width * height
	Shape.Segment as (start, end) => end - start
	Shape.Radius as r => r * 2
}
console.log(measure(Shape.Segment((2, 7)))) -- 5
```

A pattern shared by several alternatives can select their common fields. Its rest keeps the remaining fields of the matched alternative. See [conditionals](/control-flow/conditionals).

## Function parameters

Write the pattern followed by its type. Defaults can read earlier bindings in the same pattern or in earlier parameters.

```fa
type User = { name: String, email: String }
function greet = (prefix: String, { name, email }: User) => {
	console.log("{prefix} {name} <{email}>")
}
greet("Hello", { name = "Ana", email = "ana@example.com" })
```

An anonymous structure parameter gives a type to each field.

```fa
function greet = ({ name: String, greeting: String = "Hello" }) => {
	console.log("{greeting}, {name}!")
}
greet({ name = "Ana" }) -- Hello, Ana!
```

An array parameter can fail its length check on entry. Propagate `IndexError` in the function signature or let the compiler infer the error. The caller handles it as for any other throwing call.

```fa
function head = ([first, ...tail]: Array<Integer>): Integer
	throws IndexError
=> first + tail.length
console.log(head([5, 6, 7]) catch _ => 0) -- 7
console.log(head([]) catch _ => 0) -- 0
```

### Ownership of parameters

The ownership rules of the parameter also apply to its pattern. Most parameters borrow their parts. Storing a borrowed binding where copying is impossible gives `MEM002`. A defaulted binding or rest requires a copy, with `MEM003` for values that cannot be copied. A default can read earlier bindings, including nested ones, but taking one gives `MEM002`.

A consumed parameter, such as a value holding a task, owns its parts. They move out at last use, and the function drops unbound parts once. A resource must stay whole for `destroy`, so nested bindings borrow its fields.

```fa planned
type Holder = { tasks: Array<Task<Integer>>, label: String }
function keep = ({ tasks }: Holder): Array<Task<Integer>> => tasks
-- The tasks move out and the function drops the label.
```

See [defining functions](/functions/defining-functions#destructuring-parameters).

## Picking fields of a type

Destructuring extracts values. To build a type from some fields of another type, use the `Pick` and `Omit` [type functions](/types/type-functions).

```fa
type User = { name: String, email: String, password: String }
type Contact = Pick<User, { name, email }>
type PublicUser = Omit<User, { password }>
```

:::implementation
## Implementation details

### Level 2

The [checker](../../packages/checker/src/destructuring.rs) holds the source once and introduces bindings in pattern order. [Field defaults](../../conformance/level-2/destructuring/defaults.fa) branch on presence. Array patterns check the last required position before binding items and form a slice for rest. [Object rest](../../conformance/level-2/destructuring/union-rest.fa) projects the remaining fields of the chosen alternative.

A [module pattern](../../packages/checker/src/startup/patterns.rs) produces a record of bindings in one initializer. Each declared name then reads its field into independent module storage. [Module tests](../../conformance/modules/level-2/pattern-values/) exercise access through an exported namespace. [Function entry](../../conformance/level-2/destructuring/argument-defaults.fa) binds patterns before later defaults need their names. [Loop bindings](../../conformance/level-2/destructuring/loops.fa) retain the original path to each field or tuple element.

### Level 3

A [reference pattern](../../conformance/level-3/references/fields.fa) borrows its [source once](../../conformance/level-3/references/pattern-once.fa). Each field, tuple item or [array element](../../conformance/level-3/references/array-pattern.fa) retains its path to that source.

[Stored patterns](../../conformance/level-3/moves/pattern.fa) can move one field while leaving its siblings available. [Nested array patterns](../../conformance/level-3/moves/collection-projections.fa) that bind only scalars leave the array with its owner. [Destruction](../../conformance/level-3/destroy/pattern.foreign.fa) follows the bindings in reverse declaration order, then the remaining owned parts.
:::
