# Optionals

An **optional** value may hold either a value or `none`.

`none` is the single value of the type `None`. Write `T?` for `Optional<T>`, the union `T | None`.

```fa
type MaybeInteger = Integer?
type SameMaybeInteger = Optional<Integer>
type AlsoMaybeInteger = Integer | None
```

All three declarations are the same type.

### Nested optionals

`T??` is the same type as `T?` because `T | None | None` is `T | None`. There is only one `none`, so you cannot tell which level is absent.

On a collection of optionals, `get` returns a single optional. Both a stored `none` and an out-of-bounds index yield `none`.

```fa
let values: Array<Integer?> = [1, none]
console.log(values.get(1), values.get(5)) -- none none
```

When the difference matters, check the index first with `if 0 <= index < values.length`, or store a union with a named member for the missing value.

## Declaring optionals

```fa
type Dog = { name: String }

-- an optional that holds none
let missingDog: Dog? = none

-- an optional that holds a value
let foundDog: Dog? = Dog { name = "Rex" }
```

The compiler rejects `let dog: Dog = none` because `Dog` requires a value.

:::note
`None` describes an absent value. Write `Void` in the type of a function that returns nothing, as in `(message: String) => Void`. See [tuples](/values/tuples#no-unit-tuple) and [defining functions](/functions/defining-functions).
:::

## Testing for none

Use `is none` or `is not none` to test for absence.

```fa
mutable sum: Integer? = none

if sum is none {
	sum = 0
}

console.log(sum) -- 0
```

An `if` condition requires a `Boolean`. An optional such as `Dog?` needs an explicit test.

```fa
type Dog = { name: String }
function show = (dog: Dog?) => {
	if dog { console.log(dog) } -- error: E-BOOL-1
}
```

Values such as `0`, `""` and an empty collection are present.

```fa
function show = (sum: Integer?) => console.log(sum is 0, sum is not none)
show(0)    -- true true
show(none) -- false false
```

See [logical operators](/operations/logical).

## Narrowing

A test with `is none`, `is not none`, `== none` or `!= none` narrows an optional for the rest of the branch. Comparing with a literal narrows too. For example, inside `if maybe == 42`, `maybe` is `42`.

```fa
type Dog = {
	name: String
	function bark = (self) => console.log("{self.name} barks")
}

function greet = (dog: Dog?) => {
	if dog is not none {
		dog.bark() -- `dog` is a `Dog` here
	}
}

greet({ name = "Rex" }) -- Rex barks
```

After an early return for `none`, the rest of the function can use the present value.

```fa
type User = { name: String }

function greet = (user: User?) => {
	if user is none {
		return
	}

	-- Here `user` has type `User`.
	console.log(user.name)
}
```

A local, a parameter or a path through their fields can narrow. Replacing the narrowed value by assignment or a call ends that narrowing. Mutating the value itself, as in `items.push(1)`, preserves its presence. See [narrowing](/control-flow/conditionals#narrowing) for the full rules.

When its subject is a plain name, `when` narrows it in each branch.

```fa
type User = { name: String }
function show = (user: User?) => when user is {
	none => console.log("nobody")
	User => console.log(user.name)
}

show(none)             -- nobody
show({ name = "Ada" }) -- Ada
```

## Safe access

Use `?.` to read a field or call a method on an optional. Fa evaluates the receiver once. If it is `none`, the whole chain yields `none` and skips the call, including its arguments and defaults.

```fa
type User = {
	name: String
	function greet = (self, hello: String = "Hello") =>
		"{hello} {self.name}"
}

function greeting = (): String => {
	console.log("called")
	"Hi"
}

let missing: User? = none
let found: User? = { name = "Ada" }
console.log(missing?.greet(greeting()))   -- none
console.log(found?.name, found?.greet()) -- Ada Hello Ada
```

The first call prints only `none` because `greeting()` never runs. A single `?.` protects all following reads of required fields. For example, `user?.address.city` works when every user has an address. Guard each additional optional in the chain with its own `?.`.

```fa
type Address = { city: String }
type User = {
	address: Address?
	function findAddress = (self): Address? => self.address
}

function show = (user: User?) => {
	console.log(user?.address?.city, user?.findAddress()?.city)
}

show({ address = { city = "Lyon" } }) -- Lyon Lyon
show({ address = none })              -- none none
show(none)                            -- none none
```

A method that can fail still needs `try` or `catch` when called through `?.`. Only a present receiver can trigger that failure. See [errors](/values/errors).

With the planned [asynchronous calls](/advanced/concurrency), `start user?.load()` has type `Task<Result>?`. An absent receiver skips the task, arguments and defaults. Handle absence before using or awaiting that task. A detached optional start does nothing when absent. `await user?.load()` awaits the call only when present and yields `Result?`.

Using `?.` on a required value is an error. A safe call to a method that returns nothing can only be a statement.

Fa has no `?[...]` or `?(...)` operator. Narrow an optional collection before indexing it. Narrow an optional function value before calling it, including one returned by safe access.

```fa
type Labels = { format: (Integer) => String }
function show = (labels: Labels?, scores: Array<Integer>?) => {
	let format = labels?.format
	if scores is not none and format is not none {
		console.log(format(scores.get(0) ?? 0))
	}
}

show({ format = (n) => "{n} points" }, [7]) -- 7 points
```

## Fallback values

Use `??` to supply a fallback when an optional is `none`.

```fa
let items: Array<Integer> = []
let firstItem = items.get(0) ?? 0
console.log(firstItem) -- 0
```

The right side runs only when the left side is `none`. The result is optional only when the right side is optional. Using `??` on a required value is an error, including a second `??` in `a ?? b ?? c` when `b` is required. The right side can also leave the function. For example, `let user = found ?? return none` exits when `found` is `none`. See [order of operations](/operations/arithmetic#order-of-operations) for how `??` binds more loosely than `and` and `or`.

If a call returns an optional and can also fail, handle the error with `try` or `catch` before using `??` on the optional. See [errors](/values/errors).

## Optionals and errors

A search can return `User?` when finding nobody is an expected outcome. An operation that requires a user can instead fail with an error that tells the caller what went wrong.

```fa
type User = { name: String }
type Lookup = Errors { Missing }

function findUser = (id: Integer): User? =>
	if id == 12 { User { name = "Ana" } } else { none }

function loadUser = (id: Integer): User throws Lookup =>
	findUser(id) ?? throw Lookup.Missing

console.log(findUser(0)?.name ?? "anonymous") -- anonymous
let user = try loadUser(12)
console.log(user.name) -- Ana
```

Many collection operations offer both forms. The compiler requires handling `IndexError` for `items[index]` unless it can prove the index is in bounds. The call `items.get(index)` returns an optional. See [range analysis](/values/numbers#range-analysis) and [arrays](/collections/arrays).

:::implementation
## Implementation details

The [checker](../../design/checker.md#515-optionals) normalizes `T?` to a union containing `None` once. A test can narrow a local to its present value. A safe access evaluates the receiver once and guards the remaining reads. The fallback of `??` runs only on the absent path, including when it leaves the current function or loop.

The [IR](../../design/intermediate-representation.md#optionals) makes this control flow explicit. JavaScript represents absence by `undefined`. The presentation pass can recover `?.` and `??` when the required evaluation order is unchanged. The [programs](../../conformance/level-1/optionals/) run both generated forms and the interpreter.

[Safe calls](../../conformance/level-2/methods/safe-access.fa) put argument evaluation, default binding and the call on the present branch. That branch handles errors like an ordinary call. A returned optional starts a new test if the chain continues through `?.`. A future ownership check must keep a temporary receiver alive through its final access and handle cleanup on both paths.
:::
