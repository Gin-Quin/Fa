# Declaring values

## Basic declaration

A declaration introduces a name. The keyword determines what the name can designate and whether it can change.

| Declaration | Meaning | Availability |
| --- | --- | --- |
| `let` | Store an immutable value | Available |
| `mutable` | Store a value you can change | Available |
| `function` | Declare a [function](/functions/defining-functions) | Available |
| `use` | Alias a namespace or a member | Level 2 |
| `use` | Refer to a local place or an array lookup | Available |
| `mutable use` | Redirect a reference along the same owner path with `reuse` | Available |
| `use` | Bind a reference returned by a user function | Planned for level 3 |
| `state` | Maintain a mutable value whose changes can be observed | Level 6 |
| `derived` | Compute a value from reactive dependencies | Level 6 |
| `static` | Compute a value at compile time | Level 7 |

The basic declaration form is `<declaration> <identifier>[: <type>] = <value>`. An initializer is required. For example, `let total: Integer` is incomplete. If present, a type annotation constrains the initializer and gives the binding its declared type. See [inferred types](#inferred-types).

```fa
-- declaring an immutable integer
-- with a type annotation
let myNumber: Integer = 12

-- the type can be inferred, so annotations are optional
let myInferredNumber = 42

-- declaring an immutable string
let myString: String = "hello"

-- declaring an immutable array
let myArray = [1, 2, 3]
let myTypedArray: Array<Integer> = [1, 2, 3]

-- declaring an immutable object
let myObject = {
	foo = 12
	bar = "hello"
	nested = {
		baz = 42
	}
}

-- you can add type information to fields within an object
let myTypedObject = {
	foo: Integer = 12
	bar: String = "hello"
	nested: { baz: Integer } = {
		baz = 42
	}
}

-- you can declare an optional value with `?` or `Optional`
-- an optional can take the value `none`
let someNumber: Integer? = 12
let noNumber: Integer? = none
let otherNumber: Optional<Integer> = 24
```

## Inferred types

The compiler tracks both the **type** of a value and **facts** about its current contents. Without an annotation the initializer supplies a widened type. A literal gives its base type.

```fa
let answer = 42 -- Integer
let status = "ready" -- String
let numbers = [1, 2] -- Array<Integer>
function ratio = (fast: Boolean) => if fast { 1.5 } else { 2.0 }
let another: Type<answer> = 100
console.log(another, ratio(false)) -- 100 2
```

An initializer like `none` or an empty `[]` needs a type. For example, write `mutable best: Player? = none`. The compiler rejects `mutable best = none`.

`Type<answer>` and generic inference use the binding's type. An annotation such as `let small: Int8 = 42` gives `small` type `Int8`. A planned [`static`](#compile-time-values) declaration keeps the literal type.

**Flow facts** include a known literal, an integer range, the current member of a union or the length of a collection. They can prove an assignment or read safe without changing the declared type.

```fa
let five = 5 -- an Integer, known to be 5

let score: Integer<min = 0, max = 10> = five -- five is known to be 5
let items = [10, 20, 30]
let last = items[2] -- the array has three elements
```

Facts help check assignments, exhaustiveness, indices and divisors. Level 3 also uses them for [reference invalidation](/advanced/owned-references). They last while the observations they depend on stay unchanged. An assignment supplies the facts of the new value. A [contract](/functions/contracts) can supply new facts after a successful call. See [range analysis](/values/numbers#range-analysis) and [narrowing](/control-flow/conditionals#narrowing).

Without an expected type, `if` and `when` join the widened types of their branches. A literal first adapts to another branch when it fits. With `level: Int8`, the expression `if valid { level } else { 0 }` has type `Int8`. A branch that leaves with `return` or `throw` contributes no value. The union must be valid. Two overlapping integer ranges that remain after union normalization make the union ambiguous and are rejected. Mixing integer and float literals as in `if fast { 1 } else { 2.5 }` requires an annotation or a float literal such as `1.0`.

## Assignment

A bare `name = value` assigns to an existing **mutable** binding. A new name requires a declaration keyword. For example, `total = 12` fails if no declaration introduced `total`.

```fa
mutable count = 0
count = 1
console.log(count) -- 1
```

Assignment is a statement. Chaining assignments as `a = b = c` is an error. The target is evaluated from left to right before the right side. In `items[next()] = compute()`, the index is checked before `compute` runs. An invalid index stops the assignment at that step. A plain assignment can add a missing [map key](/collections/maps#access-and-update) at the final step after evaluating the value.

A target must designate a place. A [conditional value](/functions/defining-functions#mutating-parameters) has no assignable place, even through a field, index or call returning a reference into it. Assign in each branch. At level 3 you can also choose a place with [`mutable use` and `reuse`](#changing-what-a-reference-designates).

Each step of the target must remain valid until the store. A later step or the right side cannot invalidate it or replace the variable the target starts from. This [evaluation rule](/advanced/reference-checking#evaluated-before-used-after) applies to `=`, compound assignments such as `+=` and `.=`. The following level 3 example computes the value before selecting the destination.

```fa planned
function grow = (items: Array<Integer>): Integer mutates items => {
	items.push(4)
	1
}

mutable items = [1, 2, 3]
-- try items[0] = grow(items) would invalidate the selected item
let grown = grow(items)
try items[0] = grown
```

## Immutable values

A `let` binding is deeply immutable. You cannot reassign it, modify an object field or add or remove a collection item.

```fa
let value = 12
let object = { foo = 12 }
console.log(value, object.foo) -- 12 12
```

Both `value += 1` and `object.foo += 1` would be errors here.

## Mutable values

Use `mutable` to allow changes to the value or to its parts.

```fa
mutable myValue = 12

myValue += 1 -- this works

mutable myObject = { foo = 12 }

myObject.foo += 1 -- this works too

myObject = { foo = 14 } -- and this works as well
```

## Namespace aliases with `use`

At level 2, `use` gives a shorter name to a namespace or one of its members. An alias can appear at the top level or inside a block. It follows the original declaration, including its access rules. See [imports](/operations/destructuring#imports).

```fa
namespace tools = {
	function twice = (n: Integer) => n * 2
}
use math = tools
function calculate = (n: Integer): Integer => {
	use { twice as double } = math
	double(n)
}
console.log(calculate(4)) -- 8
```

## References with `use`

At level 2, `let` and `mutable` store independent values. The level 3 [ownership rules](/advanced/memory-management#copies-moves-unique-values-and-shared-handles) distinguish ordinary values, structures, unique values and synchronization handles. Ordinary values including strings keep value semantics. Structures move at last use and otherwise require `copy value` (`MEM004`). Unique values move and cannot be copied (`MEM003`). Synchronization handles share state.

The level 3 form of `use` names a place without copying it or taking ownership. Reading or writing through the alias accesses the original value. The current compiler supports locals, fields, array items, `Array.get` and [`Array.find`](/collections/arrays#common-methods). Reference results of user functions, slices and the remaining collection lookups are planned.

```fa
type Person = { name: String }
mutable people: Array<Person> = [{ name = "Ana" }, { name = "Bao" }]
let copied = people[1]
use referenced = people[1]
referenced.name = "Cleo"
console.log(copied.name, people[1].name) -- Bao Cleo
```

A reference can designate a value, a field, an element such as `people[1]` or a [slice of a string](/values/strings#slices). A call returning a reference can also supply it. For example, `use ana = people.add(...)` binds a new pool element and `use score = scores.get("ana")` binds an optional reference.

An ordinary value expression such as `5`, a call returning an owned value like `makePerson()` or a conditional expression like `if ready { a } else { b }` cannot supply a reference. Use `let` to keep a value or `mutable use` and `reuse` to choose between places.

Inside `if box.child != none`, `use child = box.child` still designates the optional field. After a call that clears the field, `child` reads `none`. An explicit `use child: Child = box.child` designates the present child. Replacing the field invalidates that reference.

When the place holds a reference, like a relation field, `use` binds the target of that reference. For example, `use next = node.next` designates the node that `node.next` points at, and a later write to `node.next` doesn't change what `next` designates. See [`use` and `mutable use`](/advanced/reference-checking#use-and-mutable-use).

Writing through an alias requires a mutable owner. The alias cannot outlive its target. An operation that may move the underlying storage or remove the target invalidates the alias. For example, `people.push(...)` may reallocate the array and `people.pop()` removes its last element. Declare an invalidated alias again before using it. See [owned references](/advanced/owned-references#after-invalidation).

### Changing what a reference designates

A `use` reference designates the same place for its lifetime. Assignment writes through it. A `mutable use` reference can change its destination with `reuse`.

```fa
type Player = { name: String, score: Integer }
mutable players: Array<Player> = [
	{ name = "Ana", score = 3 }
	{ name = "Bao", score = 7 }
]
mutable use best = players[0]
for player in players {
	if player.score > best.score {
		reuse best = player
	}
}
best.score += 10
console.log(players[1].score) -- 17
```

- `reuse` redirects the original binding even from an inner block. It cannot redirect a plain `use`.
- The destination must be a place or a reference result of the declared type with the same owner. Here `best` is a `Player in players` and can only designate an element of `players`.
- An optional reference can be cleared with `reuse best = none`. Guard it with `if best is not none` before writing through it again. See [optional references](/advanced/reference-checking#a-reference-that-may-designate-nothing).
- A `mutable use` into an immutable collection can be redirected and remains read-only.
- `use other = best` keeps the place selected at that moment. Redirecting `best` later leaves `other` unchanged.

A lookup can miss. Test the reference before writing through it. An alias created before `reuse` keeps its original location.

```fa
mutable scores = [3, 5]
mutable use selected = scores.get(1)
use saved = selected
if selected is not none {
	selected += 2
}
reuse selected = none
console.log(saved, selected, scores) -- 7 none [3, 7]
```

Place references also support [destructuring](/operations/destructuring#declaring-values) with `use`, as in `use { name, age } = person`.

## Compile-time values

The planned `static` declaration computes a value at compile time. The compiler replaces each use with its value in the output.

```fa planned
static maximumUsers = 1000
static version = @readFile("version.txt")

console.log(version) -- compiled to `console.log("1.4.2")`
```

A `static` value must be initialized with an expression the compiler can evaluate. Compile-time evaluation is deterministic and excludes the clock, the network and random numbers. See [metaprogramming](/advanced/metaprogramming).

## Functions

Use `function` for a function declaration. A lambda such as `(x) => x + 1` can appear as an argument, a field or a return value. The compiler rejects a direct lambda declaration like `let add = (a: Integer, b: Integer) => a + b`. You can bind an existing function value with `let`.

```fa
let product = multiply(6, 7)
function multiply = (a: Integer, b: Integer): Integer => a * b
let times = multiply
console.log(product, times(3, 4)) -- 42 12
```

Functions at the top level of a file and inside `type` declarations are [hoisted](/functions/defining-functions#hoisting), so they can be called before the declaration. A local function becomes visible after its declaration. Module-level values initialize in dependency order. Learn more about [functions](/functions/defining-functions).

## Reactive values

At level 6 a **state value** is a mutable value that can trigger side effects when it changes. Declare it with `state`.

`derived` declares a read-only value computed from state values and other derived values. It is always up to date when read. A read triggers recomputation if a dependency changed.

```fa planned
state x = 12

-- derived from a state value
derived doubled = x * 2

-- derived from another derived value
derived quadrupled = doubled * 2

x = 4
assert doubled == 8
assert quadrupled == 16
```

Learn more about [reactivity](/advanced/reactivity).

## Function Parameters

Function parameters are read-only by default. To compute a new value at level 2, return it. For example, `input.foo += input.bar` would be an error in the following function.

```fa
type Pair = { foo: Integer, bar: Integer }
function increaseFoo = (input: Pair): Pair => {
	mutable result = input
	result.foo += input.bar
	result
}
let pair = Pair { foo = 12, bar = 2 }
console.log(increaseFoo(pair).foo, pair.foo) -- 14 12
```

Under the level 3 ownership rules, parameters are **immutable references** by default. A function can read the caller's value without copying it. Resources borrow as well. Task-consuming parameters transfer ownership as described in [unique values](/advanced/memory-management#unique-values).

A function that modifies its caller's value must declare the `mutates` effect. This can describe an entire argument, a field like `mutates input.foo` or an index like `mutates items[index]`. Only a mutable argument is accepted.

```fa planned
type Pair = { foo: Integer, bar: Integer }
function increaseFoo = (input: Pair) mutates input.foo => {
	input.foo += input.bar
}
mutable pair = Pair { foo = 12, bar = 2 }
increaseFoo(pair)
```

An effect allows changes to fields or collection elements. The parameter itself cannot be replaced. This permits a plain reference on every target, including JavaScript. Primitive parameters such as numbers, booleans and strings therefore cannot be mutated. Return the updated value.

```fa
function incremented = (value: Integer) => value + 1
console.log(incremented(12)) -- 13
```

See [defining functions](/functions/defining-functions).

## Module-level values

A value declared at the top of a file or in a namespace lives for the program's lifetime. All functions reading the declaration see the same storage. A `mutable` module value can be replaced as a whole, including a primitive. Its own place stays stable.

At level 2, a standalone program or script can update a mutable binding at the top level. Functions can read the current value. The bindings of a module-level [pattern](/operations/destructuring) share one evaluation of their initializer and can change independently.

```fa
function initial = () => ({ name = "Ana", active = true }, 0)
mutable ({ name, ...details }, count) = initial()
function describe = () => console.log(name, details.active, count)
describe() -- Ana true 0
count += 1
describe() -- Ana true 1
```

Files in `library/` and `application/` contain only declarations. [Module values](/architecture/modules#module-level-values-and-initialization) initialize once in dependency order. Handle any error in an initializer with `catch`. An initialization cycle is a compile error.

### Changes from functions

Level 3 adds effects for functions that modify module values. The full path names exactly what can change. In this example `register` can append a name and `reset` can replace the whole array.

```fa planned
mutable names: GrowingArray<String> = []
function register = (name: String) mutates names.length => {
	names.push(name)
}
function reset = () mutates names => {
	names = []
}
```

A module can also export a mutable value. In the planned pool example below, the file `people.fa` supplies a stable place. Assigning an empty collection through that place destroys all the old people, as `people.clear()` would.

```fa planned
-- people.fa
use Person = folder.Person
export mutable: Pool<Person> = []
```

```fa planned
-- In a neighboring file
use people = folder.people

function restart = () mutates people => {
	use ana = people.add({ name = "Ana" })
	people = []
}
```

Only the top-level code of its file can read a module reference into a changing value such as `use first = numbers[0]`. A function must obtain the reference itself or take it as a parameter such as `first: Integer in numbers`. Any function can read a reference into a `let` value or an alias of a field. See [module-level references](/advanced/reference-checking#module-level-references).

## Shadowing

Declaring a name that already exists in an **enclosing** scope shadows it for the rest of the current scope. This applies to `use` aliases too. The [module path prefixes](/architecture/modules#name-lookup) `folder`, `root`, `library`, `deps` and `std` cannot be shadowed.

```fa
let value = 1

do {
	let value = 2      -- shadows the outer `value`
	console.log(value) -- 2
}

console.log(value) -- 1
```

An initializer cannot see the name being declared. In `let value = value + 1`, the right side reads the outer binding. Two declarations of `value` in the same scope are a compile error.

The only exception is [declaring an invalidated reference again](/advanced/owned-references#after-invalidation) with `use`. An inner redeclaration ends with its block, leaving the outer reference invalid. To repair a reference from inside a branch or loop, declare it with `mutable use` and move it with [`reuse`](#changing-what-a-reference-designates). A `mutable use` is never declared again. See [declaring again](/advanced/reference-checking#declaring-again).

## Unused values

The compiler warns about unused locals, parameters and `catch` bindings. Start a name with `_` to mark it intentionally unused, as in `catch _error => 0`.

## End of scope

A local binding ends with its scope.

```fa
do {
	let numbers = [1, 2, 3]
	console.log(numbers.length)
}
```

Under the level 3 ownership rules, each declaration destroys the values it still owns at scope exit. A moved value is destroyed by its new owner. A `use` binding ends without destroying its target. These rules require no garbage collector. See [memory management](/advanced/memory-management).

:::implementation
## Implementation details

The [checker](../../design/checker.md) resolves each name to its declaration and records which places are writable. Facts about a local can eliminate a check until a write invalidates them. A declaration whose initializer never completes does not introduce a live value.

[Lowering](../../design/lowering.md) evaluates each step of an assignment target before the right side. It saves the earlier value of an operand when a later expression could change it. An indexed write checks its index before evaluating the value. The interpreter uses copy-on-write aggregates and JavaScript uses the [sharing rule](../../design/javascript-output.md#record-sharing) to preserve independent values.

At level 2, [module lookup](../../packages/checker/src/modules/paths.rs) resolves namespaces and lexical aliases. [Startup](../../packages/checker/src/startup.rs) checks dependencies, diagnoses initialization cycles and supplies the same module storage to functions and the entry point. A [module pattern](../../conformance/level-2/modules/pattern-values.fa) initializes once, then exposes each binding separately. [Shared reads](../../conformance/level-2/modules/live.fa) observe later writes.

The [reference checker](../../design/checker.md#8-level-3) tracks the owner, path and presence of local aliases. [Lowering](../../design/lowering.md#local-references) retains the original owner while saving any earlier indices that a later step can change. See [the target evaluation decision](../../design/decisions.md#evaluate-the-target-before-the-value).
:::
