# Declaring values

## Basic declaration

In Fa, you declare values using a declaration keyword:

- `let` to declare an immutable value
- `mutable` to declare a mutable value
- `use` to give another name to an existing value, without copying it
- `mutable use` to declare a reference that can later designate another value, with `reuse`
- `static` to declare a value computed at compile time
- `function` to declare a function (see [defining functions](/functions/defining-functions))
- `state` to declare a mutable value that can be observed for changes
- `derived` to declare a value that is computed from other reactive values

All these statements have the same syntax:

`<declaration> <identifier>[: <type>] = <value>`

The value is mandatory: `let total: Integer` alone is an error. The type annotation is optional if it can be inferred from the value. When it is present, it is a constraint: the value must satisfy the type, and the declared value has the annotated type (see [inferred types](#inferred-types)).

Basic examples:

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

The compiler knows two things about a value: its **type**, and **facts** about its current content.

The type of a value declared without annotation is the **widened** type of its initializer: a literal gives its base type, never a literal type.

```fa
let answer = 42          -- an Integer
let status = "ready"     -- a String
let numbers = [1, 2]     -- an Array<Integer>
let ratio = if fast { 1.5 } else { 2.0 } -- a Float
```

A value that gives no type, like `none` or an empty `[]`, needs an annotation: `mutable best = none` is an error, write `mutable best: Player? = none`.

This is the type that `Type<answer>` returns and that generic inference uses. An annotated value has the annotated type: `let small: Int8 = 42` is an `Int8`. A [`static`](#compile-time-values) value is the exception: it keeps its literal type.

On top of the type, the compiler keeps **flow facts** about each place: its exact literal value, its integer range, the union member it was narrowed to, the length of a collection. Facts make more programs valid, without changing the type:

```fa
let five = 5 -- an Integer, known to be 5

let score: Integer<min = 0, max = 10> = five -- valid: `five` is known to be 5
let items = [10, 20, 30]
let last = items[2] -- no error possible: `items` is known to have 3 items
```

Facts are used to check assignments, exhaustiveness, indices, divisors and [reference invalidation](/advanced/owned-references). They last while the observations they depend on stay unchanged. An assignment supplies the facts of the new value. A [contract](/functions/contracts) can supply new facts after a successful call. See [range analysis](/values/numbers#range-analysis) and [narrowing](/control-flow/conditionals#narrowing).

When an `if` or a `when` has no expected type, its type is the union of the widened types of its branches. A literal branch first adapts to the type of the other branches when it fits: `if valid { level } else { 0 }` with `level: Int8` is an `Int8`. A branch that never finishes, like `return` or `throw`, adds nothing to the type. The union must be a valid type: mixing integer and float literals in the branches without an expected type is an error (`if fast { 1 } else { 2.5 }` needs an annotation, or `1.0`), and so is mixing two integer types whose ranges overlap.

## Assignment

There is no way to introduce a name without a keyword. A bare `name = value` assigns a new value to an existing **mutable** value; it never declares one.

```fa
mutable count = 0
count = 1 -- assignment

total = 12 -- error: `total` is not declared
```

An assignment is a statement, not a value: `a = b = c` is an error. The target is evaluated before the value, from left to right, as in JavaScript: in `items[next()] = compute()`, `next` is called before `compute`. Each step of the target is checked when it is evaluated: an index out of bounds fails before the value is computed (`try items[9] = compute()` doesn't call `compute`). Only a new key, added to a map by the last step of the target, waits for the value.

The target must designate a place. A [conditional value](/functions/defining-functions#mutating-parameters) has no place to assign through, even through a field, an index or a call that returns a reference into it. Assign in each branch, or choose the place with [`mutable use` and `reuse`](#changing-what-a-reference-designates).

The steps of the target are held from where they are evaluated to the store: a later step or the value must not invalidate them, nor replace the variable the target starts from. This is the rule of [evaluated before, used after](/advanced/reference-checking#evaluated-before-used-after), the one of a `use` declared at each step. It holds for `=`, the compound assignments (`+=`, …) and `.=`. Compute the value first:

```fa
function grow = (items: Array<Integer>): Integer mutates items => {
	items.push(4)
	1
}

mutable items = [1, 2, 3]
try items[0] = grow(items) -- error: `grow` invalidates `items[0]`, which is evaluated before it and used after it

let grown = grow(items)
try items[0] = grown -- valid
```

## Immutable values

By default, all values declared with `let` are constants with "deep immutability":

- you cannot re-assign the value
- you cannot change any fields in the object
- you cannot add or remove items in a collection

```fa
-- by default, "let" declares a constant value
let myValue = 12

myValue += 1 -- error: cannot reassign an immutable value

let myObject = { foo = 12 }

myObject.foo += 1 -- error: cannot change the field of an immutable object
```

## Mutable values

To create a mutable value, declare it with the `mutable` keyword:

```fa
mutable myValue = 12

myValue += 1 -- this works

mutable myObject = { foo = 12 }

myObject.foo += 1 -- this works too

myObject = { foo = 14 } -- and this works as well
```

## References with `use`

`let` and `mutable` store an owned value. Ordinary values (including strings) keep value semantics; structures move at last use, or require `copy value` when the source stays usable (`MEM004`). Unique values move and cannot be copied (`MEM003`); synchronization handles share state. See [copies and moves](/advanced/memory-management#copies-moves-unique-values-and-shared-handles). `use` gives another name to a place without copying or taking ownership. Reading or writing through it reads or writes the original value.

```fa
mutable people: Array<Person> = [Person { name = "Ana" }, Person { name = "Bao" }]

let copied = people[1]     -- a copy: changing it leaves the array untouched
use referenced = people[1] -- an alias of the element inside the array

referenced.name = "Cleo"
console.log(people[1].name) -- "Cleo"
```

`use` accepts:

- a **place**: a value, a field, an element (`people[1]`), a [slice of a string](/values/strings#slices), which gives an alias of that place,
- a **call that returns a reference**, which binds that reference: `use ana = people.add(...)`, or `use score = scores.get("ana")`, an optional reference.

Anything else after `use` is an error: `use count = 5`, `use person = makePerson()` and `use chosen = if ready { a } else { b }` have no single place to designate. Use `let` to keep such a value, or `mutable use` and `reuse` to choose between places.

Inside `if box.child != none`, `use child = box.child` still designates the optional field. After a call that clears the field, `child` reads `none`. An explicit `use child: Child = box.child` designates the present child. Replacing the field invalidates that reference.

When the place holds a reference, like a relation field, `use` binds the target of that reference: `use next = node.next` designates the node that `node.next` points at, and a later write to `node.next` doesn't change what `next` designates. See [`use` and `mutable use`](/advanced/reference-checking#use-and-mutable-use).

An alias can be written through only if the original value is mutable, and it cannot outlive the value it refers to. If the memory it points into is mutated (for example by `people.push(...)`, which may reallocate the array), or if its place is removed (`people.pop()` removes the last element, `people[1]`), the alias is invalidated: using it afterwards is a compile error until it is declared again. See [owned references](/advanced/owned-references#after-invalidation).

### Changing what a reference designates

A reference declared with `use` designates the same place for its whole life: its address never changes. Assigning it writes into the value it designates.

To declare a reference that can designate another place later, declare it with `mutable use`, then move it with `reuse`:

```fa
mutable players: Array<Player> = [Player { name = "Ana", score = 3 }, Player { name = "Bao", score = 7 }]

mutable use best = players[0]

for player in players {
	if player.score > best.score {
		reuse best = player -- `best` now designates this player: nothing is copied or written
	}
}

best.score += 10 -- writes into the best player of `players`
```

- `reuse` changes the place the reference designates, while `=` writes into the designated value, as with any `use`.
- `reuse` is not a declaration: it moves the reference where it was declared, even from an inner block.
- The type of the reference doesn't change: `best` is a `Player in players`, so it can only designate another element of `players`.
- Only a reference declared with `mutable use` can be moved: `reuse` on a `use` is a compile error.
- `reuse` takes the same forms as `use` (a place, or a call that returns a reference), and must give the declared type, with the same owner. When the type is optional, `reuse best = none` is allowed: `best` then designates nothing, and can't be written until `if best is not none` proves it designates a place again (see [references that may designate nothing](/advanced/reference-checking#a-reference-that-may-designate-nothing)).
- A `mutable use` can be declared on an immutable collection: it designates read-only places, and can still be moved with `reuse`.
- `use other = best` designates the place `best` designates at that moment: a later `reuse best = ...` doesn't move `other`.

`use` also works with destructuring and imports:

```fa
use { name, age } = person
use { Button as UIButton, Card } = ui.components
```

## Compile-time values

`static` declares a value that is computed by the compiler. It is used plainly, like any other value: every use is replaced by its value in the compiled output.

```fa
static maximumUsers = 1000
static version = @readFile("version.txt")

console.log(version) -- compiled to `console.log("1.4.2")`
```

A `static` value must be initialized with an expression the compiler can evaluate. Compile-time evaluation is deterministic: it cannot read the clock, the network or random numbers. See [metaprogramming](/advanced/metaprogramming).

## Functions

Functions are declared with the `function` keyword:

```fa
function add = (a: Integer, b: Integer): Integer => a + b
```

A lambda such as `(x) => x + 1` is accepted anywhere a value is expected (an argument, a field, a returned value), except as the value of a declaration. Declaring a function with `let` is an error:

```fa
let add = (a: Integer, b: Integer) => a + b -- error: use `function` to declare a function
```

At the top level of a file and inside `type` declarations, functions are hoisted: they can be used before the line that declares them. Inside a block, a function is visible after its declaration. Module-level values are initialized in the order of their dependencies: see [hoisting](/functions/defining-functions#hoisting).

```fa
-- `multiply` can be used even though it is declared below
let product = multiply(6, 7)

function multiply = (a: Integer, b: Integer): Integer => a * b
```

Learn more about [functions](/functions/defining-functions).

## Reactive values

A **state value** is a mutable value that can trigger side effects when it changes. Declare it with `state`.

`derived` declares a read-only value computed from state values and other derived values. It is always up to date when read: it is recomputed on read when one of its dependencies changed.

```fa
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

Function parameters are **immutable references**: the function reads the caller's value without copying it, and cannot change it. Resources borrow too; Task-consuming parameters transfer ownership as specified in [unique values](/advanced/memory-management#unique-values).

```fa
function increaseFoo = (input: { foo: Integer, bar: Integer }) => {
	-- compiler error: cannot mutate an immutable parameter
	input.foo += input.bar
}
```

To change a parameter, a function declares the mutation as an **effect** in its signature, with `mutates`:

```fa
function increaseFoo = (input: { foo: Integer, bar: Integer }) mutates input => {
	input.foo += input.bar -- this works
}
```

The effect can be as precise as a single field (`mutates input.foo`) or a single index (`mutates items[index]`). See [defining functions](/functions/defining-functions).

Calling a mutating function requires a mutable value:

```fa
let myValue = { foo = 12, bar = 2 }

-- compiler error: `increaseFoo` mutates `input`, but `myValue` is immutable
increaseFoo(myValue)

mutable myMutableValue = { foo = 12, bar = 2 }

-- this works
increaseFoo(myMutableValue)
```

A function can only change the inside of a parameter: it can update the fields of an object or the elements of a collection, but it cannot replace the parameter itself. This way, a parameter compiles to a plain reference on every target, including JavaScript, where a value can't be replaced through a reference.

```fa
function increaseFoo = (input: { foo: Integer, bar: Integer }) mutates input => {
	-- compiler error: cannot reassign a function parameter
	input = {
		foo = input.foo + input.bar
		bar = input.bar
	}

	-- this works
	input.foo += input.bar
}
```

For the same reason, a parameter of a primitive type (numbers, booleans, strings, ...) cannot be mutated:

```fa
function increment = (value: Integer) mutates value => { -- error: a primitive parameter cannot be mutated
	value += 1
}

-- return the new value instead
function incremented = (value: Integer) => value + 1
```

## Module-level values

A value declared at the top of a module (a file of `library/` or `application/`, see [modules](/architecture/modules)), or as a member of a namespace, lives as long as the program. Its place never moves: its address is stable, whether it is modified field by field or replaced as a whole. Unlike a parameter, it can be replaced, even if it is a primitive.

```fa
export mutable: Pool<Person> = []
```

```fa
-- if the value above is in "people.fa", in a function of another file
function restart = () mutates people => {
	use ana = people.add({ name = "Ana" })
	people = [] -- this works too: every person is destroyed, as with `people.clear()`
}
```

The files of `library/` and `application/` contain only declarations, so module-level values are changed from functions. They are initialized once, in the order of their dependencies: see [module-level values and initialization](/architecture/modules#module-level-values-and-initialization).

A module-level reference (`use first = numbers[0]`) into a value that can change is read only by the top-level code of its file: a function takes it as a parameter (`first: Integer in numbers`) or gets it itself, since other code may change `numbers` before the function runs. A reference into a `let` value, or an alias of a field, is read by any function: see [module-level references](/advanced/reference-checking#module-level-references).

A function that modifies a module-level value declares it in its effects, with the full path, like a parameter (see [mutating parameters](/functions/defining-functions#mutating-parameters)). The path says exactly what the function may change:

```fa
function register = (name: String) mutates people.size => {
	people.add({ name = name }) -- can only add people
}

function reset = () mutates people => {
	people = [] -- can change anything
}
```

## Shadowing

Declaring a name that already exists in an **enclosing** scope shadows it for the rest of the current scope:

```fa
let value = 1

do {
	let value = 2      -- shadows the outer `value`
	console.log(value) -- 2
}

console.log(value) -- 1
```

The value of a declaration doesn't see the name being declared: in `let value = value + 1`, the `value` on the right is the outer one.

Declaring the same name twice in the **same** scope is a compile error:

```fa
let value = 1
let value = 2 -- error: `value` is already declared in this scope
```

The only exception is an invalidated reference, which is declared again with `use` (see [owned references](/advanced/owned-references#after-invalidation)). A redeclaration inside an inner block is a new name that ends with that block: after the block, the outer reference is still invalidated. To repair a reference from inside a branch or a loop, declare it with `mutable use` and move it with [`reuse`](#changing-what-a-reference-designates). A `mutable use` is never declared again. See [declaring again](/advanced/reference-checking#declaring-again).

## Unused values

A local value, a parameter or the error of a `catch` that is never used is a warning. Start its name with `_` to say that it is unused on purpose: `catch _error => 0`.

## End of scope

Every owned value still held by its declaration is destroyed at the end of that scope; a moved value is destroyed by its new owner: there is no garbage collector. A `use` alias does not own anything, so it simply stops existing at the end of its scope; the value it refers to is destroyed with its own scope. See [memory management](/advanced/memory-management).

```fa
do {
	let numbers = [1, 2, 3]
	console.log(numbers.length)
} -- `numbers` is destroyed here
```

:::implementation
## Implementation details

The analyzer follows projections and the declared owner of a returned reference to check the source of a write or a `use`. It rejects a conditional source before lowering the assignment.

### Native

- Stores obey the [ownership categories](/advanced/memory-management#copies-moves-unique-values-and-shared-handles). A move transfers inline fields or collection headers and ownership flags without deep copying. Explicit `copy` calls the existing specialized copy operation. Runtime collections with owning or uncertain uses start in suitable storage; fresh returns construct directly in their destination. The compiler never inserts a deep copy to rescue an escape from frame storage.
- Borrowed parameters are pointers to caller storage (register scalars pass by value with the same semantics). Storing a borrowed collection requires explicit `copy`; resource parameters never become callee-owned. The Task-consuming ABI transfers its owner instead.

- **Module-level `let` values with a known value are constants**: folded into the code that reads them, or stored once in read-only data, never reloaded in a loop (the analyzer gives their values, `Analysis::module_constants`). Other immutable module-level values are invariant loads.
- A `use` alias is a pointer to its place. A slice is a pointer and a length.
- A `mutable use` is a pointer variable; `reuse` stores a new pointer.

### JavaScript

- Moves are JavaScript assignments. Explicit `copy` uses the type's generated copy function or the structural helper, never `structuredClone`. Ordinary object stores preserve value semantics; primitives and strings use JavaScript value semantics. The ownership checker, rather than JavaScript object identity, decides which collection stores are legal.
- A `use` alias of an owned field reads the field through its owner, including after a replacement. A relation field binds its current target. Other object and collection references use the JavaScript object itself.
- A `use` alias of a primitive place has no JavaScript equivalent: the compiler evaluates the container and the key or index once, into locals, and rewrites each use of the alias into the place (`use score = player.score` then `score += 1` compiles to `player.score += 1`).
- A `mutable use` of a primitive place is a pair of locals (container, key or index), which `reuse` reassigns.
- Facts and inferred types don't exist at runtime: they only remove checks.
- An assignment to an unproven index is `faIndexSet(items, index, value)` when the value has no effect (checking at the write can't be told apart then: `items[index] = index` in a loop stays one call); otherwise the index goes through `faNormalizeIndex` into a local before the value is computed.

### Compile time

- The steps of the target are evaluated into temporaries, then the place (without the last step of a map target) is read once, which checks every step, then the value is computed and written (`target_first` in `comptime/lower.rs`).
:::
