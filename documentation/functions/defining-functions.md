# Functions

## Defining functions

Declare a named function with `function`. A [predicate](/functions/contracts#predicates) gives a name to a condition.

:::tip
The compiler supports functions, methods, function values, generic calls, `async`, `throws`, [contracts](/functions/contracts), requirements and the effects below across files.
:::

```fa
function add = (a: Integer, b: Integer): Integer => a + b
```

The syntax is close to TypeScript's arrow functions:

```ts
// in TypeScript
const add = (a: number, b: number): number => a + b
```

The complete form of a function declaration is:

```
[async] function name = <GenericParameters>(parameters): ReturnType throws Errors requires name: Type mutates path invalidates path [where condition]… [ensures condition]… => body
```

- `<GenericParameters>` are the [generic parameters](#generic-functions) of the function, between angle brackets. They are part of its signature, so a lambda can have them too.

- `async` marks a function that can be awaited. It is never inferred from the body: `await` is only allowed in an `async function`, an async lambda, a [`start do`](/control-flow/do#start-do) block, a test, and at the top level of a standalone file. See [concurrency](/advanced/concurrency).
- `: ReturnType` is the type of the returned value.
- `throws Errors` lists the errors the function can fail with. See [errors](/values/errors).
- `requires name: Type` lists the values the function needs from its caller's environment. See [requirements](/advanced/requirements).
- `mutates path` lists what the function modifies. See [mutating parameters](#mutating-parameters).
- `invalidates path` lists the places the function can remove, or make designate another element. See [invalidating references](#invalidating-references).
- `where condition` gives a fact the caller must prove before the body runs.
- `ensures condition` gives a fact the function must prove whenever it returns successfully.

Every part except the name, the parameters and the body is optional, following the rules below. When several parts are present, they are always written in this order. [Generic parameters](#generic-functions) start the signature, before the parameters: `function first = <Item>(items: Array<Item>) => ...`.

The parameter and result types, effects (`throws`, `requires`, `mutates`, `invalidates`) and any `where` and `ensures` clauses form the [contract](/functions/contracts) of a function. Callers use this contract without reading the body. The compiler checks these clauses on direct calls and calls through a function value, using the signature visible to the caller.

### Return type and effects

For a **single expression** (any body that doesn't start with `{`), the return type and the effects are inferred. With an explicit [`ensures`](/functions/contracts#writing-a-contract), declare the effects and the type of any result used in the guarantee.

```fa
-- valid: the return type is inferred
function addOne = (x: Integer) => x + 1
```

If the body is a **block** (it starts with `{`), they must be declared explicitly. A block without a return type returns nothing: the value of its last expression is dropped.

```fa
-- valid: explicit return type
function addOne = (x: Integer): Integer => {
	let result = x + 1
	result
}

-- The compiler warns that this block drops the result.
function discard = (x: Integer) => {
	x + 1
}

-- valid: returns nothing
function greet = (name: String) => {
	console.log("Hello, {name}!")
}
```

This way, the signature of a function with a non-trivial body always documents everything the function can do. Dropping the last value is a warning only when computing it has no effect, like `x + 1`: a block that ends with a call like `people.add(...)` drops its result silently.

An assignment can be the whole body. It gives nothing:

```fa
state count = 0

function increment = () => count += 1 -- returns `Void`, mutates `count`
```

A body made of an `if`, a `when` or a `do` is a single expression, even with blocks inside: the return type and the effects of the function follow the same inference rules.

A function that calls itself, directly or through other functions, must declare its return type. Its effects follow the rules of any other function: they include what its calls to itself change.

A function's declared `throws` and `mutates` must describe the effects of its body. Declaring `throws ParseError` when no `ParseError` can escape, or declaring a mutation that the body never performs, is an error. A declared mutation path can cover a more precise path in the body, as described in [reference checking](/advanced/reference-checking#what-a-body-may-do).

A function whose return type is `Never` never returns: it always throws, stops the program, or loops forever.

The unused pure-value warning also applies to other statements of a block or a file: `x + 1` on its own is a warning.

### Returning a value

The value of a function is the value of the last expression of its body. Use `return` to exit the function early:

```fa
function classify = (value: Integer): String => {
	if value < 0 {
		return "negative"
	}

	if value == 0 {
		return "zero"
	}

	"positive" -- the last expression is the returned value
}
```

`return` always exits the function, even from inside a [`do` block](/control-flow/do). In a function without a return type, `return` has no value.

## Parameters

Parameters are declared with a name and a type. They can have a default value:

```fa
function greet = (name: String, greeting: String = "Hello") => {
	console.log("{greeting}, {name}!")
}
```

A default value is evaluated at each call that doesn't pass the argument, like in JavaScript, and can use the parameters declared before it:

```fa
function slice = (
	text: String
	start: Integer = 0
	end: Integer = text.length
) => try text[start..end]

console.log(try slice("hello", start = 2)) -- llo
```

A default that names a place, such as an earlier parameter, a module value or an item of one, lends it like the same argument written in the call. In a local function, it can also name a variable of the function around it. Nothing is copied.

A default value runs during call binding, before the body. For `start`, binding happens when the task is created, with the written arguments in source order; only the body waits for the task's first turn. Its effects, including errors, belong to that call and are declared in the function's signature when the body is a block. A failing started default fails the `start` expression and releases previously evaluated owned arguments.

The parameters and the top-level declarations of the body share one scope: declaring a value with the name of a parameter is an error.

When a function returns a reference into a parameter that owns a resource or task, pass that argument explicitly. Omitting it is `REF004`, even if you read the result immediately.

A default for a reference parameter must itself be a reference into its declared collection. It is checked where the parameter is declared, with the preceding parameters in scope. For example, `value: Integer in owner = owner.add(7)` is valid; a literal `7` or an element of another collection is not (`REF020`).

### Named arguments

Arguments can be passed by position or by name. Positional arguments come first, named arguments after:

```fa
function move = (x: Integer, y: Integer, speed: Integer = 1) => {
	console.log("Moving to ({x}, {y}) at speed {speed}")
}

move(1, 2)
move(1, 2, speed = 3)
move(1, speed = 3, y = 2)
move(x = 1, y = 2, speed = 3)

move(x = 1, 2) -- error: a positional argument can't follow a named argument
move(1, 2, x = 3) -- error: `x` is already given
```

A direct call can use named arguments and defaults, including through a `function` alias. A call through a [function value](#function-types) takes positional arguments only. Writing a default in a function type is an error (`FN030`). Defaults come from the exact written declaration across files and generic instantiations. Structural type equality never selects another declaration's defaults. When an anonymous nested annotation has no written default owner, supply the argument explicitly.

### Variadic parameters

A parameter prefixed with `...` collects the remaining arguments into an array. A function has at most one variadic parameter, and it must be the last one.

```fa
function sum = (...values: Integer): Integer => {
	mutable total = 0
	for value in values {
		total += value
	}
	total
}

sum(1, 2, 3) -- 6
sum()        -- 0

-- Spread an existing collection into the remaining arguments.
let numbers = [1, 2, 3]

sum(...numbers)
sum(0, ...numbers, 4)
```

Inside `sum`, `values` is an `Array<Integer>`. Any collection whose elements have the type of the variadic parameter can be spread, in the positional arguments that fill the variadic parameter only. A variadic parameter is never passed by name.

`console.log` and `console.error` take any number of printable arguments. Spread a collection to print its items on the same line. The call evaluates each argument once, from left to right. An empty collection contributes no arguments.

```fa
let scores = [7, 5]
console.log("scores", ...scores) -- scores 7 5

let write: (String, ...Integer) => Void = console.log
write("final", ...scores, 9) -- final 7 5 9
```

A function that [mutates](#mutating-parameters) its variadic parameter changes the caller's individual arguments. The collected array belongs to the call. Changing its length, reordering it or replacing an item is an error (`EFF016`). To change an array, take an `Array` parameter.

```fa
type Counter = { count: Integer }

function resetAll = (...counters: Counter) mutates counters => {
	for counter in counters {
		counter.count = 0 -- the caller's counters are reset
	}
}

function dropLast = (...counters: Counter) mutates counters => {
	counters.pop() -- error: only the items of a variadic parameter can change
}

function removeLast = (counters: Array<Counter>) mutates counters => {
	counters.pop()
}
```

### Mutating parameters

By default a function can read a parameter and cannot modify it. Passing an argument lends it to the function for the duration of the call, regardless of its size. Storing a parameter in a field, collection or result follows the [ordinary assignment rules](/values/declaring-values#function-parameters).

```fa
type Player = {
	name: String
	score: Integer
}

function addBonus = (player: Player) => {
	player.score += 10 -- error, the parameter is read-only
}
```

Use `mutates` to declare which parameters a function can modify. A call that changes the caller's data needs a mutable argument.

```fa
type Player = { name: String, score: Integer }
function addBonus = (player: Player) mutates player => {
	player.score += 10
}

let alice = Player { name = "Alice", score = 0 }
addBonus(alice) -- error, Alice is immutable

mutable bob = Player { name = "Bob", score = 0 }
addBonus(bob) -- bob.score is now 10

addBonus(Player { name = "Cleo", score = 0 }) -- error, temporary value
```

A literal is a temporary value whatever it builds: an object, an array, a set or a map, also when it is spread into a variadic parameter (`...[player]`). The same rule applies to a field or an item of a literal given to a mutating parameter.

An argument is lent only where it is written as a place (a name, a member, an item). A conditional (`if`, `when`, `??`, `catch`), a block or a loop given as an argument is a value of the call's own, and so is one used as a method's receiver or read through a member (`(if flag { first } else { second }).name`): given to a mutating parameter or receiver, alone or through a member or an item of it (`(if flag { first } else { second }).items`), each of its results that is a literal or a place (a call returning a reference included) is refused (the change would be lost), and one that can't be copied (a value that owns a task or a resource) is refused as an argument a parameter borrows, a receiver, a member's or an index's target (also through `?.`), a `for` loop's iterable, a `when` subject or an interpolation's part (a parameter that owns its argument, as `push`'s does, takes it). Call the function in each branch, or choose the place with `mutable use` and `reuse` (see [Changing what a reference designates](/values/declaring-values#changing-what-a-reference-designates)).

A mutation is declared with the precision you need:

- the whole parameter: `mutates player`,
- a field: `mutates player.score`,
- an element, at an index given by another parameter: `mutates scores[index]`,
- the same field of every element: `mutates players[..].score`.

Several mutations are separated by commas: `mutates player.score, scores[index]`. The full grammar of these paths, including `[..]` (every element) and ranges of indices, is given in [places and paths](/advanced/reference-checking#places-and-paths).

```fa
type Player = { name: String, score: Integer }
function resetScore = (player: Player) mutates player.score => {
	player.score = 0
	player.name = "" -- error: only `player.score` is declared as mutated
}

function resetAt = (scores: Array<Integer>, index: Integer)
	throws IndexError
	mutates scores[index]
=> {
	try scores[index] = 0 -- the assignment can fail
}

function resetAll = (players: Array<Player>) mutates players[..].score => {
	for player in players {
		player.score = 0
	}
}
```

An assignment whose target can fail, like an index that the compiler can't prove in bounds, is prefixed with `try`, or the function handles the error another way. See [errors](/values/errors).

A precise effect tells the caller exactly which parts of a value can change: the other fields, and the other elements, are guaranteed untouched.

A mutation keeps the mutated place valid, but replacing a value destroys what it owned. The compiler deduces from the type of the path which local references the call invalidates: none for a flat value, like `mutates player.score` with an `Integer` score, and every reference into the value otherwise, like the slices of `player.name` for `mutates player.name`. See [mutations](/advanced/owned-references#mutations).

A mutable parameter can only be modified from the inside: its fields or its elements. The parameter itself can't be replaced, so a parameter of a primitive type (numbers, booleans, strings...) can't be mutated. Return the new value instead:

```fa
-- Error, a primitive parameter cannot be mutated.
function increment = (value: Integer) mutates value => {
	value += 1
}

function incremented = (value: Integer) => value + 1
```

A function that modifies a [module-level value](/values/declaring-values#module-level-values) declares the path it can change.

```fa
mutable people: GrowingSet<String> = []
function register = (name: String) mutates people.size => {
	people.add(name)
	people = [] -- error: only `people.size` is declared as mutated
}
```

Unlike a parameter, a module-level value can be replaced: a function that declares `mutates people` can write `people = []`.

A private value of another file has no path that `mutates` can name (`EFF003`). When a function changes one through the functions of that file, write its body as one expression, whose effects are inferred: `function reset = () => do { … }`.

A value passed to a mutated parameter can't overlap anything else the call uses: another argument, a requirement or a module-level value that the function uses, or a reference captured by a callback argument. `swap(team, team)` with two mutated parameters is an error, since both arguments designate the same value; so is any call where the compiler can't prove that they are distinct. `use` aliases can still designate the same value as each other. See [arguments that alias](/advanced/reference-checking#arguments-that-alias).

### Effects through links

A method traversing [links](/advanced/relations#links-without-a-reverse-side) declares writes at the target collection: `mutates self.nodes[..].world`. `mutates node.world` covers only its starting place, not every node reached recursively. Changing `node.children` declares that field alone; appending nodes declares `self.nodes.size`. There is no implied reverse write. Growth and link writes preserve target aliases; a broad `mutates self.nodes` still needs the complete-owner containment proof because it could reset the pool.

Use `(self, node: Node in self.nodes)` for a dependent reference parameter and `: Node in self.nodes` for a reference result. Function values, generic functions and imports retain this owner substitution; an inferred ordinary return is not a reference. The complete [scene example](/advanced/relations#complete-scene) snapshots its scalar-only Transform before recursion. Passing `node.world` directly to a call that may mutate every world overlaps if a child points back to node; links do not assert a tree.

### Invalidating references

Some operations remove a precise element of a collection, or shift the following ones: deleting an element of a `Pool` or a `Map` removes it, deleting an element of an `Array` shifts the elements after it. The local references to these elements must be declared again before being used.

A function that can do this declares it with the `invalidates` effect:

```fa planned
type Inventory = {
	items: Pool<String>

	function remove = (self, item: String in self.items) invalidates item => {
		self.items.delete(item)
	}
}
```

`invalidates` implies `mutates`: there is no need to write both for the same path. Invalidating an element of a collection also changes its size: here, `invalidates item` with `item: String in self.items` implies `mutates self.items.size`.

A mutation keeps the place valid, while an invalidation means that the place may have disappeared, or may now designate another element. An invalidation always names precise places:

| Effect | Invalidates the local references to |
| --- | --- |
| `invalidates self[key]` | the element at `key` (`Map.delete`) |
| `invalidates self[index..]` | the elements from `index` on (`Array.delete`) |
| `invalidates element` | the element `element` (`Pool.delete`) |

An operation that affects a whole collection, like `Array.push` (which may reallocate the array) or `Set.add` (which may rehash the set), declares `mutates self`: mutating a collection already invalidates every reference into it.

The paths are evaluated with the values before the call: `Array.pop` declares `invalidates self[self.length - 1]`, the last element before it is removed. They follow the grammar of [places and paths](/advanced/reference-checking#places-and-paths): several invalidations are separated by commas, and `invalidates self[index..]` covers a range of elements.

The compiler uses these effects to track which references are still valid after a call. See [owned references](/advanced/owned-references) and [collections](/collections/arrays).

### Inferred effects

Like the return type, `mutates` and `invalidates` are inferred when the body is a single expression, and must be declared when the body is a block:

```fa
-- inferred: `mutates names`
function addGuest = (names: Array<String>) => names.push("guest")

-- invalid: the block mutates `player` without declaring the change
type Player = { score: Integer }
function reset = (player: Player) => {
	player.score = 0
}
```

An inferred effect works exactly like a declared one: `addGuest` can only be called with a `mutable` array. Inferred effects are part of the interface of the function: changing the body can change them.

## Pure functions

A function is **pure** when a call can do nothing but compute its result:

- it doesn't throw (no `throws`),
- it doesn't mutate or invalidate anything but its own local values (no `mutates`, no `invalidates`),
- it has no requirements (no `requires`) and isn't `async`,
- it doesn't read a module-level `mutable` or [reactive](/advanced/reactivity) value,
- it doesn't call, directly or not, a platform primitive that has an effect outside the program: input and output, `console`, the clock, randomness.

Purity follows from the effects and the body. Planned uses include [compile-time evaluation](/advanced/metaprogramming), recomputing a [`derived`](/advanced/reactivity) value and combining a chain of [collection methods](/control-flow/loops#iterating-with-methods) into one pass.

```fa
function square = (x: Integer) => x * x -- pure
function logSquare = (x: Integer) => console.log(x * x) -- not pure: it prints
```

## Hoisting

At the top level of a file and inside a type, the order of declarations does not matter: a function can be used before it is declared.

Module-level values can also be used by the functions declared above them. They are initialized in the order of their dependencies: a cycle between the initializers of module-level values is an error (see [modules](/architecture/modules)).

Inside a block, a function is available after its declaration, and it can use the values declared before it in the block. It can call itself, but two functions of a block can't call each other: declare them at the top level instead.

```fa
function main = () => {
	let greeting = "Hello"

	function greet = (name: String) => console.log("{greeting}, {name}!")

	greet("John")
}
```

## Recursion

A function can call itself:

```fa
function repeatText = (text: String, times: Integer<min = 0>): String =>
	if times == 0 { "" } else { text + repeatText(text, times - 1) }

repeatText("ab", 3) -- "ababab"
```

## Anonymous functions

An anonymous function (also called a lambda) uses the same syntax, without the `function` keyword and the name. Parameters always have parentheses.

```fa
let doubled = [1, 2, 3].map((x) => x * 2)

function makeAdd = (y: Integer) => (x: Integer) => x + y
```

A lambda can be written wherever a value is expected (an argument, a return value, a field, an element of a collection), except as the value of a declaration. A named function must always be declared with `function`:

```fa
let addOne = (x: Integer) => x + 1 -- error, use `function addOne`
```

A declared function can still be given to a value, like any value: `let f = add` is a plain function value, called with positional arguments only. `function f = add` is an [alias](#function-expressions), which keeps the named arguments and the default values.

A lambda takes its types from the function type that is expected where it is written: the types of its parameters, its return type and its effects. What the expected type leaves open, like the result type `Result` of `map`, is inferred from the body. The rule of [declared effects](#return-type-and-effects) only applies to `function` declarations: a lambda with a block body has the return type of the expected function type, and returns nothing when that type has no return type. A lambda with no expected type at all, like a field of an object literal without type, annotates its parameters, and its return type and effects are inferred from its body, whatever its form.

```fa
let names = [" Ada ", "John"]
let lengths = names.map((name) => {
	let trimmed = name.trim()
	trimmed.length -- `map` infers `Integer` for `Result`
})
```

A lambda can declare fewer parameters than its expected type, like in JavaScript: `items.map((item) => item.name)` ignores the other arguments that `map` may pass.

The body of a lambda after `=>` is a block when it starts with `{` (see [braces](/getting-started/syntax-basics#braces)). To return an object literal from a lambda, write its type: `(x) => Point { x = x, y = 0 }`.

### Closures

An anonymous function, or a function declared inside a block, can use the values of the scope around it: it **captures** them. How it captures depends on whether it **escapes**, that is, whether it can be called after the current call of the enclosing function, or from another task: a closure doesn't escape only when it is called, or given as an argument to a parameter that doesn't store it (see [functions as parameters](#functions-as-parameters)); it escapes when it is stored (in a local value, a field, a collection, a module-level value), given another name by a [function alias](#function-expressions) or a [composition](/functions/function-composition), returned, passed to a parameter that stores it, captured by another escaping closure, or started as a detached task.

A closure that **doesn't escape** reads the current value of each capture when called.

```fa
function main = () => {
	mutable greeting = "Hello"

	function greet = (name: String) => console.log("{greeting}, {name}!")

	greeting = "Bye"
	greet("John") -- Bye, John!
}
main()
```

A closure that stays within the call can update a captured `mutable` local. Each call to `addToTotal` below changes the same `total`.

```fa
function sumOf = (numbers: Array<Integer>): Integer => {
	mutable total = 0

	function addToTotal = (value: Integer) => {
		total += value -- valid: `addToTotal` doesn't escape
	}

	for number in numbers {
		addToTotal(number)
	}
	total
}
console.log(sumOf([2, 3])) -- 5
```

A closure that **escapes** owns immutable captures. A lambda takes them where it is written. A local function takes them at its declaration. When a function escapes, even a direct call to that function uses the saved values. A local function that it calls also sees those copies.

```fa
function remember = (): (() => Integer) => {
	mutable count = 3
	function read = () => count
	let saved = read
	count += 1
	saved
}

let readCount = remember()
console.log(readCount()) -- 3
```

An escaping closure takes a snapshot when created. Ordinary values copy. A structure moves at its last use and otherwise requires an explicit snapshot (`MEM004`). A borrowed parameter, [`use`](/advanced/memory-management#aliases) alias or loop item cannot surrender its owner. First create `let snapshot = copy input`, then capture `snapshot` at its last use.

An escaping closure cannot retain a reference into storage that may disappear before the call (`MEM004`). Capture data with `let name = holder.name` or keep the owner alive. The same restriction on writes applies to captured references and loop items. Worker transfer also obeys [thread safety](/advanced/concurrency#thread-safety-and-synchronization).

```fa
function main = () => {
	mutable count = 0
	let settings = { display = { scale = 2 } }
	let sizes = [1, 2, 3]
	mutable callbacks: Array<() => Void> = []

	use display = settings.display

	-- `map` calls the closure without storing it.
	let scaled = sizes.map((size) => size * display.scale)
	console.log(scaled)

	-- The stored callback keeps its own copy.
	callbacks.push(() => console.log(display.scale))

	callbacks.push(() => {
		count += 1 -- error, the saved count is immutable
	})
}
```

A value that can't be copied, like a [task](/advanced/concurrency#tasks) or a value of a type with a [`destroy`](/advanced/foreign-code#releasing-c-resources) function, can't be captured by an escaping closure.

Under these ownership rules, a write to a captured local is visible to the enclosing function and needs no declared effect. To share state with an escaping closure, pass it as a mutated parameter or return the new value. The compiler can share immutable storage when no write or lifetime difference can be observed. This optimization never authorizes a forbidden collection copy. A closure cannot capture a `mutable use` alias.

Module-level values are not captured: a closure uses them directly, like any function, and declares their mutations in its effects. Module-level references are the exception: one that can be invalidated (a `mutable use`, or a reference into a collection or a string that isn't a `let`) is read only by the top-level code of its file and the lambdas it calls without storing them, so a function takes it as a parameter instead (see [module-level references](/advanced/reference-checking#module-level-references)). [Requirements](/advanced/requirements) are not captured either: they are resolved where the closure is called.

## Functions as parameters

A parameter can be a function. When the receiving function only calls the callback or forwards it to another function that also uses it immediately, the callback can read a local at the time of the call.

```fa
type Visit = (Integer) => Integer
function invoke = (f: Visit, n: Integer): Integer => f(n)
function show = () => {
	mutable factor = 1
	function scale = (n: Integer) => n * factor
	factor = 3
	console.log(invoke(scale, 4)) -- 12
}
show()
```

The compiler infers whether a function **stores** a callback. It can store one in a field, a collection, a module-level value or a returned closure. This information belongs to the function's interface. Giving a callback to a [task](/advanced/concurrency#tasks) that the function keeps doesn't store it: the task uses it, with what it reads, [until it ends](/advanced/concurrency#tasks-and-references).

The compiler treats a callback as stored unless every use calls it or forwards it to another parameter that only uses it during the call. Forwarding can use positional or named arguments. Storing it even in a local variable, list or object counts as an escape. So does capturing it in another escaping closure. An indirect call or a union constructor can retain any argument. A detached task stores the callbacks that it uses.

Callbacks of `map`, `filter`, `reduce`, `find`, `every`, `some`, `sort` and `deleteWhere` on collections may read the current captures. Other built-ins such as `push`, `insert`, `add` and `getOrInsert` can store a callback. The planned [iterators](/control-flow/loops#element-by-element-with-values) can borrow their callbacks because they cannot leave the enclosing function. A callback given to `send` or `submit` of a worker pool escapes. See [closures](#closures).

The effect of a callback depends on how the function uses it.

- A callback that **stays within the call** runs during the call or, for a lazy iterator, when the iterator runs. Its effects become effects of the call. For instance, passing a callback that throws to `map` makes the call throw. A function given to a recursive call inside the recursion must declare what it changes on its own parameters when the recursive functions use a module-level `mutable` value it may receive (`EFF021`).
- A callback that **a task can call** may still read the current captures, but its errors would reach nobody: its function type must declare them (`E-ERR-3`).
- A parameter that is **stored** may be called later, from anywhere. Its function type must declare every effect of the argument, as for any [value of a function type](#function-types).

```fa
let texts = ["1", "3"]
let numbers = try texts.map((text) => try Integer.parse(text))
console.log(numbers) -- [1, 3]
```

Collection methods propagate errors from their callbacks. Declare possible errors in the function type to store a callback or handle its errors inside the receiving function.

```fa
type Parse = (String) => Integer throws ParseError
function read = (text: String): Integer throws ParseError =>
	try Integer.parse(text)
let parse: Parse = read
console.log(parse("123") catch _ => -1) -- 123
```

Storing a callback by mutating a parameter requires mutation effects.

```fa
type Button = {
	label: String
	onClick: () => Void
}

-- The type of a stored handler must cover all its effects.
function setHandler = (button: Button, handler: () => Void)
	mutates button.onClick
=> {
	button.onClick = handler
}

type SaveError = Errors { Failed }
function save = (): Void throws SaveError => { throw SaveError.Failed }
mutable button = Button { label = "Save", onClick = () => {} }
-- Error, `onClick` does not declare the errors of `save`.
setHandler(button, () => try save())
```

Calling a parameter that is only invoked or forwarded needs no `try` if its type has no `throws`. Any additional errors supplied by the caller belong to that caller. The function cannot catch these errors. A `catch` around such calls alone is an error. When the expression also contains failing calls of its own, the handler catches only their errors.

If the parameter's type explicitly declares `throws E`, its declared errors follow the ordinary `try` and `catch` rules inside the function. The function can intercept them. Its own signature declares only the errors that can still escape: an error handled without being thrown again is absent from that signature; manually throwing it again makes it part of the signature.

## Function expressions

The right side of a `function` declaration can be any function that is known at compile time, not only an anonymous function.

An alias of another function:

```fa
function add = (n: Integer, amount: Integer = 1) => n + amount
function plus = add
console.log(plus(n = 4)) -- 5
```

A [composition](/functions/function-composition) of functions:

```fa
function add = (a: Integer, b: Integer = 1) => a + b
function double = (x: Integer) => 2 * x
function addAndMultiply = add then double
console.log(addAndMultiply(3)) -- 8
```

A partial application, using the `with` keyword to bind some parameters:

```fa
function xyz = (x: Integer, y: Integer, z: Integer) => x + y + z

function xz = xyz with (y = 0)

xz(1, 2) -- 3
```

The result of a function factory, when its arguments are known at compile time:

```fa
function makeAdd = (y: Integer) => (x: Integer) => x + y

function add3 = makeAdd(3)
```

The compiler recognizes a factory that builds a closure from literals, known functions and local names for those values. General evaluation of [pure](#pure-functions) factories with compile-time arguments, including `static` values, is planned. Store a factory result with `let` when it needs runtime evaluation.

```fa
function makeAdd = (y: Integer) => (x: Integer) => x + y
function apply = (amount: Integer): Integer => {
	let add = makeAdd(amount)
	add(5)
}
console.log(apply(2)) -- 7
```

A declaration can also give the function type explicitly. The lambda then takes its types from it:

```fa
type Comparator = (a: Integer, b: Integer) => Integer

function ascending: Comparator = (a, b) => a - b
```

### Partial application with `with`

`function with (name = value, ...)` builds a function that has the remaining parameters, in their order and with their defaults:

- parameters are bound by name only, and a bound parameter can't be passed again,
- names come from the visible signature, including a function-valued parameter or field, even when an underlying function uses different names,
- bound values are evaluated once in source order at the `with` expression, and stored under the [escaping-capture rules](/advanced/memory-management#closures): structures require `copy` unless they can move, and unique values cannot be bound (`MEM003`),
- a parameter that the function mutates, and a variadic parameter, can't be bound,
- the new function has the effects of the original one,
- on a generic function, type parameters fixed by the bound arguments are specialized. Any remaining parameters can be used only in the permitted named-function or callback scope. Storing or returning the result as a generic function value is an error (`GN030`).

The compiler infers a type argument from a bound value. For example, `pair with (x = 0)` fixes `Item` to `Integer`. You can also write `pair<Integer> with (x = 0)`.

```fa
function pair = <Item>(x: Item, y: Item) => (x, y)
function fromZero = pair with (x = 0)
console.log(fromZero(4)) -- (0, 4)
```

Binding `x` here leaves `Right` free. Each call to `fromStart` can choose its own type for `y`.

```fa
function join = <Left, Right>(x: Left, y: Right) => (x, y)
function fromStart = join with (x = "start")
console.log(fromStart(1), fromStart<Boolean>(true))
-- ("start", 1) ("start", true)
```

In the next example the visible name is `amount`.

```fa
type Bound = () => Integer
function increment = (value: Integer): Integer => value + 1
function bind = (operation: (amount: Integer) => Integer): Bound =>
	operation with (amount = 2)
let bound = bind(increment)
console.log(bound()) -- 3
```

`with` binds like a call: `add with (b = 1)` needs no parentheses. With runtime values, `with` gives a regular value: `let addTax = addPercent with (rate = readRate())`.

## Generic functions

A function can take type parameters, written between angle brackets at the start of its signature. A capitalized parameter is a type parameter:

```fa
function first = <Item>(items: Array<Item>): Item? => items.get(0)

first([1, 2, 3])     -- Item is inferred as Integer
first<Float>([1, 2]) -- Item is given explicitly
```

Inferred type parameters get the base type of the arguments: `[1, 2, 3]` is an `Array<Integer>`, so `Item` is `Integer`, not a literal or a ranged integer.

A type parameter can be constrained with `:`:

```fa
function increment = <T: { n: Integer }>(item: T): Integer => item.n + 1
console.log(increment({ n = 3, label = "foo" })) -- 4
```

A generic body must respect the constraints of its parameters. The compiler also checks each concrete specialization. See [generics](/types/generics) for constraints, defaults, compile-time value parameters, [generic lambdas and function types](/types/generics#generic-lambdas-and-function-types), and how `<` and `>` are told apart from the comparison operators.

## Function types

The type of a function is written like its signature, without the body:

```fa
type Comparator = (a: Integer, b: Integer) => Integer
type Callback = (message: String) => Void
type Parser = (String) => Integer throws ParseError
```

Effects use the same syntax in a function type as in a declaration.

```fa
type Database = { name: String }
type User = { id: String }
type LoadError = Errors { Missing }
type Player = { score: Integer }
type Loader = (id: String) => User throws LoadError requires database: Database
type Reset = (player: Player) => Void mutates player
```

Asynchronous function types also carry the `async` modifier.

```fa
type Handler = async (request: Request) => Response
```

Parameter names are optional in function types: `(Integer, Integer) => Integer`. They are needed when an effect refers to a parameter, like `mutates player`.

A function can be stored in a value of a function type only if the type declares all of its effects, so that a call through the value has the same effects as a direct call:

```fa
type Player = { score: Integer }
type Reset = (player: Player) => Void mutates player
function addBonus = (player: Player) mutates player => {
	player.score += 10
}

let reset: Reset = addBonus -- valid: `Reset` declares `mutates player`
-- Error, this type omits the mutation.
let callback: (player: Player) => Void = addBonus
```

A function `f` fits a function type `T` when:

- they have the same number of parameters, matched by position (except a lambda, which may declare fewer); each parameter of `T` is accepted by the corresponding parameter of `f`,
- the return type of `f` is accepted by the return type of `T`; a `T` returning `Void` accepts any return type, and the value is dropped,
- every effect of `f` is declared by `T`. Effect paths are matched by position: `mutates player` in `T` covers `mutates p` in `f` when `p` is its first parameter. A declared path covers the paths below it: `mutates player` covers `mutates player.score`,
- `f` is `async` only if `T` is: an `async` function can't be stored in a function type without `async`, while a function that isn't `async` can be stored in an `async` function type. A lambda is `async` when its expected function type is (see [async function types](/advanced/concurrency#async-function-types)).

For a [contract](/functions/contracts#passing-functions), the type must preserve all preconditions of the function and can expose only guarantees the function provides.

A function type may declare effects that the stored function doesn't have: callers handle them anyway. Inside a function type, a parameter that is itself a function counts as stored: its argument must declare every effect. The last parameter of a function type can be variadic, like `(...values: Integer) => Integer`, which only a function with a variadic parameter of the same type fits. Calling a value of a function type passes the arguments by position only: named arguments and default values don't go through function values.

`Void` is the return type of a function that returns nothing. It's only written in function types: in a function declaration, a block without a return type already returns nothing. `Void` can be a type argument, like `Task<Void>`, but a value of type `Void` can't be bound with `let`. It is distinct from `None`, the type of `none` (see [special types](/types/operations#special-types)).

## Methods and function pointers

Inside a type, the keyword makes the difference between methods and function pointers:

- `function` declares a function that **belongs to the type**. It is a **method** if its first parameter is `self`, and an **associated function** otherwise.
- `name: Type` declares a **field**, stored in each instance. A field can hold a function: it is then a **function pointer**.

```fa
type Counter = {
	value: Integer

	-- field: a function pointer, stored in each instance
	format: (value: Integer) => String

	-- associated function (no `self` parameter)
	function create = (start: Integer): Counter => Counter {
		value = start
		format = (value) => "{value}"
	}

	-- method
	function double = (self): Integer => self.value * 2

	-- method calling a function pointer
	function display = (self) => console.log(self.format(self.value))
}

mutable counter = Counter.create(12)
counter.display() -- 12
counter.format = (value) => "Value: {value}"
counter.display() -- Value: 12

let twice = Counter.double
console.log(twice(counter)) -- 24
```

Rules:

1. `self` must be the first parameter and has no type annotation.
2. A method that modifies its instance declares it with `mutates self` (or a field of `self`), and can only be called on a `mutable` instance.
3. Methods are not stored in instances and cannot be replaced. Function pointers are stored in each instance and can be set or replaced like any other field.
4. Methods can only be declared in `type` declarations. Anonymous objects only contain data, which can include function pointers.
5. A field and a method can't have the same name.
6. Inside the type, an associated function is called through the type (`Self.create(0)` or `Counter.create(0)`), and a method through `self` (`self.double()`).

A method can be used as a function value through its type: `Human.describe` is a function whose first parameter is the instance, as in `humans.map(Human.describe)`. Through an instance, a method must be called: `human.describe` without parentheses is an error, write a lambda, `() => human.describe()`. There is no hidden capture of the instance.

A method call is resolved at compile time, from the type written in the code for the value: a parameter typed `Human` calls the methods of `Human`, even when the argument is a `Hero` with a method of the same name. On a union, a compatible common method is available without narrowing: parameter names and types agree, result types and effects are joined, and the actual alternative supplies the method. Otherwise narrow first. Methods are not part of [structural typing](/advanced/structural-typing): only data fields are compared. In a generic function, a method called on a value of a type parameter is resolved on the actual type, for each instantiation (see [generics](/types/generics)).

## Destructuring parameters

A parameter can be destructured, like in TypeScript: write the extracted fields, then the type of the parameter.

```fa
type SomeObject = {
	foo: String
	bar: Integer
	baz: Boolean
}

function someFunction = (prefix: String, { foo, bar }: SomeObject) => {
	console.log(prefix, foo, bar)
}

someFunction("Values:", { foo = "Hello", bar = 42, baz = true })
```

A destructured field can have a default, used when the field holds `none`: `({ count = 1 }: Options)`. It runs like a [default value](#parameters) of a parameter, inside the call: it sees the parameters and fields before it, and its errors are the function's, declared with `throws` when the body is a block. When the field holds a [structure](/advanced/memory-management#copies-moves-unique-values-and-shared-handles), the local with a default is a copy, because the default is a value of its own. A resource can't be copied, so its field can't have a default (`E-DST-4`): name the whole parameter and test the field in the body. A default for a field the parameter's type doesn't have is an error (`E-DST-3`): it would always make the value, so make it in the body instead (`let missing = …`).

### Anonymous structure parameter

When the type of the object is not declared elsewhere, write its fields and their types directly in the parameter. Each field becomes a local value, and fields can have default values:

```fa
function greet = ({ name: String, greeting: String = "Hello" }) => {
	console.log("{greeting}, {name}!")
}

greet({ name = "John" })
greet({ name = "Jane", greeting = "Hi" })
```

There is one form per situation:

- with a **named** type, destructure it: `({ x, y }: Point)`,
- with an **anonymous** type, use an anonymous structure parameter: `({ x: Integer, y: Integer })`.

Destructuring a parameter with an inline anonymous type is valid, but the compiler emits a warning, and the formatter rewrites it into an anonymous structure parameter:

```fa
-- warning: use an anonymous structure parameter
function greet = ({ name, greeting }: { name: String, greeting: String }) => {
	console.log("{greeting}, {name}!")
}
```

After formatting, the same declaration reads as follows.

```fa
function greet = ({ name: String, greeting: String }) => {
	console.log("{greeting}, {name}!")
}
```

:::note
Unlike TypeScript, `{ foo: String }` in a parameter never renames a field: in Fa, `:` is always followed by a type. Fields are renamed with `as`: `({ foo as bar }: SomeObject)`. See [destructuring](/operations/destructuring#renaming-fields).
:::

Destructured parameters can't keep a name for the whole value. If you need it, take the parameter as a whole and [destructure](/operations/destructuring) it in the body:

```fa
type Point = { x: Integer, y: Integer }
function readPoint = (point: Point) => {
	let { x, y } = point
	console.log(x, y, point)
}
```


:::implementation
## Implementation details

### Levels 1 and 2

A [direct call](../../design/checker.md#528-named-arguments-and-parameter-defaults) binds written arguments in source order. The caller supplies omitted defaults in parameter order. A default can read the names of an earlier [destructured parameter](../../conformance/level-2/destructuring/argument-defaults.fa). It runs in a generated entry of the function when it must wait for the default of a field in that pattern.

The caller proves the preconditions on the resulting arguments. The callee proves its guarantees on every normal return. The [contracts design](../../design/contracts.md) traces the same proof through a conversion between function types.

A [closure](../../conformance/ir/level-2/closures.ir) binds the leading arguments of a function. A stored value carries its captured values. For a [direct call or forwarded callback](../../conformance/level-2/borrowed-callbacks.fa) that cannot escape, lowering can supply current locals instead. Module reads use the current module value. [Composition](../../conformance/level-2/composition.fa) and [partial application](../../conformance/level-2/partial-application.fa) use ordinary checked functions. An indirect call has a concrete signature.

### Level 3

[Declared paths](../../packages/checker/src/access/declarations.rs) name a parameter by position or a module value by declaration. A [call](../../packages/checker/src/access/calls.rs) substitutes the caller's places, including [variadic arguments](../../conformance/level-3/effects/variadic-forward.fa). [Reference results](../../packages/checker/src/access/returns.rs) preserve their owner through the signature. A default providing an owner must live long enough for the returned reference.

[Callback analysis](../../packages/checker/src/functions/effects.rs) follows calls and forwarding, including [recursive calls](../../conformance/level-3/effects/recursive-error.fa). [Capture analysis](../../packages/lowering/src/ownership/captures.rs) keeps the places read by borrowed closures live. Escaping closures own their snapshots and cannot modify them.

### Native target

[Native calls](../../design/native-code.md#4-functions) pass scalars by value and larger values by address. See [who owns an argument](../../design/decisions.md#who-owns-an-argument) and [the owner contract](../../design/decisions.md#reference-results-carry-their-owner-contract).
:::
