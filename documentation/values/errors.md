# Errors

In Fa, errors are values. A function declares the errors it can fail with in its signature, using the `throws` keyword, and the compiler ensures that every error is either propagated or handled.

## Why not exceptions?

When exceptions can escape without appearing in a function's signature, a caller can easily miss a failure. Recovering a payload also requires knowing the type of the thrown value.

Fa keeps the familiar `throw`, `try` and `catch` keywords. The function's signature gives the compiler the set of possible errors at each call, including calls through a stored function or to a function in another file.

## Declaring error types

Use `type` and the `Errors` type constructor to declare an error type. Its members use the syntax of a [union](/types/unions).

```fa
type ApiError = Errors {
	AuthenticationError
	TimeoutError
	NetworkError
}
```

Each error can carry data.

```fa
type ApiError = Errors {
	AuthenticationError = {
		userId: String?
	}
	TimeoutError = {
		duration: Integer
	}
	NetworkError = {
		message: String
	}
}
```

A `throw` transfers its error to the handler or caller. Storing an error follows the same [ownership rules](/advanced/memory-management) as storing another value. Carry data that describes a resource, such as an identifier, a path or a message. Keep the resource with its owner.

Under the [ownership rules](/advanced/memory-management#unique-values), an error payload cannot own a unique value. This includes a `Task`, a resource with `destroy`, a built-in lifetime owner such as a `TcpStream` or a `Subscription`, and a value owning one through its fields, tuples, optionals, unions or collections. The compiler reports `MEM005` on the member's payload. The same rule applies at each concrete instantiation of a generic payload. Copies of shared synchronization handles (`Mutex`, `Channel` and the atomics) share the same handle and are allowed.

```fa
type Failure = Errors { Bad = { task: Task<Integer> } } -- error: MEM005
```

## The `Error` type

The built-in type `Error` accepts every member of every `Errors` type. It exposes `toString(): String`, which gives the qualified name of the member and its data, such as `ApiError.NetworkError { message = "Connection lost" }`. Narrow to a member before reading its data. Use `is` to tell error types apart in a union.

```fa
type ApiError = Errors { NetworkError = { message: String } }
type StorageError = Errors { Full }

function describe = (error: ApiError | StorageError): String => {
	if error is ApiError {
		return "the API failed"
	}
	"the storage failed"
}

let problem = ApiError.NetworkError { message = "Connection lost" }
let error: Error = problem
console.log(error.toString())
console.log(describe(problem)) -- the API failed
```

As with every `is` on a type, a test that the compiler can decide (like `is Error` on a value that is always an error) is a warning when it is always true, and an error when it is never true.

Fa also provides built-in error types for operations that can fail.

| Error | Data | Thrown by |
| --- | --- | --- |
| `IndexError` | `index: Integer`, `length: Integer` | indexing or slicing a collection with an index the compiler cannot prove in bounds (`items[index]`) |
| `CapacityError` | none (`InlineFull`) | appending to an [InlineArray](/collections/inline-arrays) when room is not proven |
| `KeyNotFound` | `key: String`, the `toString()` of the key | reading a map with a key the compiler cannot prove present (`scores["ana"]`) |
| `DivisionByZero` | — | integer `//` and `%%` when the divisor is not provably non-zero (`/` never throws) |
| `ArithmeticError` | `message: String` | `checked*` arithmetic such as `checkedAdd`, a conversion that might not fit (`Int8(value)`, `Integer(bigInteger)` or `Integer.round(value)`), integer `**` with a possibly negative exponent, or a shift by an unproven amount |
| `ParseError` | `input: String`, `message: String` | parsing text, like `Integer.parse(text)` |
| `Utf8Error` | `position: Integer`, the index of the first invalid byte | decoding bytes that are not valid UTF-8 with [`String.fromUtf8(bytes)`](/values/bytes#text-and-bytes) |
| `Cancelled` | — | awaiting a [cancelled task](/advanced/concurrency#cancelling-a-task) |

Each built-in error has a single member. It has the same name as its type, except for `CapacityError.InlineFull`. Use `IndexError` both in a declaration (`throws IndexError`) and as a pattern (`when error is { IndexError => ... }`).

What the compiler can prove is defined by the rules of [range analysis](/values/numbers#range-analysis).

Handle these operations like any call that can fail.

```fa
function third = (items: Array<Integer>): Integer throws IndexError => {
	return try items[2]
}

function firstOrZero = (items: Array<Integer>) => items[0] catch _ => 0
console.log(try third([2, 4, 6]), firstOrZero([])) -- 6 0
```

To get an [optional](/values/optionals) on a miss, use `items.get(index)` or `scores.get(key)`. See [arrays](/collections/arrays), [maps](/collections/maps) and [arithmetic](/operations/arithmetic).

## Throwing errors

A function that can fail declares its errors after its return type, with `throws`. Several error types are separated by `|`.

Use `throw` to fail with an error. A `throw` written inside `do … catch` is caught by that lexical `catch`, including a direct `throw` in the block. Without an enclosing handler in the function, the error leaves the function. A handler can throw again to propagate it. A `return` still exits the function.

```fa
type Failure = Errors { Bad }
function handled = (): Integer => do {
	throw Failure.Bad
} catch _error => 7
console.log(handled()) -- 7
```

The handler sees the state at the failure point. A value moved before the throw stays moved. Cleanup destroys only the values still owned on that path.

A function can declare a single error member when that is the only one it can throw.

```fa
type ApiError = Errors {
	AuthenticationError = { userId: String? }
	TimeoutError
}

function loadScore = (status: Integer): Integer
	throws ApiError.AuthenticationError
=> {
	if status == 401 {
		throw ApiError.AuthenticationError { userId = none }
	}
	return 42
}

console.log(try loadScore(200)) -- 42
```

A function that returns nothing omits the return type.

```fa
type ApiError = Errors { InvalidScore }
type StorageError = Errors { Full }

function saveScore = (score: Integer, full: Boolean)
	throws ApiError | StorageError
=> {
	if score < 0 { throw ApiError.InvalidScore }
	if full { throw StorageError.Full }
	console.log("Saved {score}")
}

try saveScore(12, false) -- Saved 12
```

For a named `function`, the compiler infers errors from a single expression. A block body must declare the errors it can propagate. A [lambda](/functions/defining-functions) takes its errors from its expected type where given. Otherwise the compiler infers them from the body.

Throwing an error outside the declared set is a compile error. Here `saveScore` omits `ApiError.TimeoutError`.

```fa
type ApiError = Errors { TimeoutError = { duration: Integer } }
type StorageError = Errors { Full }

function saveScore = (full: Boolean) throws StorageError => {
	if full { throw StorageError.Full }
	throw ApiError.TimeoutError { duration = 30 } -- error: E-ERR-2
}
```

A declaration such as `function read = (): Integer throws ApiError => …` gives a successful result the type `Integer`. A failure travels separately, even when the compiler infers the signature.

When a function declares `throws`, list exactly the errors that can escape. Omit an error that a `catch` handles on every path. Include it if the handler throws it again. The same rule applies to single-expression bodies and explicitly typed declarations.

The set is exact down to each variant. With `type E = Errors { Bad, Other }`, a function that can only propagate `E.Bad` declares `throws E.Bad`. Declaring `throws E` would include `E.Other` and is an error. A union lists exactly the possible variants.

### Errors in function values

A function type gives the set of errors a stored function is allowed to throw. A value of type `(x: Integer) => Integer` satisfies `(x: Integer) => Integer throws E`. The same rule applies in variables, collection items, fields, arguments and return values. A [fresh](/advanced/concurrency#cancelling-a-task) `Task<T>` satisfies `Task<T> throws E`.

Calls through a function value use its visible type. In this example, `score` must propagate or handle `ScoreError` even if the caller passes a function that always succeeds.

```fa
type ScoreError = Errors { Missing }
type Loader = (Integer) => Integer throws ScoreError

function read = (id: Integer): Integer throws ScoreError =>
	if id == 0 { throw ScoreError.Missing } else { 42 }

function score = (load: Loader, id: Integer): Integer throws ScoreError =>
	try load(id)

function fixed = (_id: Integer) => 10
let stored: Loader = read
console.log(try score(stored, 1))           -- 42
console.log(score(stored, 0) catch _ => -1) -- -1
console.log(try score(fixed, 0))            -- 10
```

An imported function keeps its signature, including any inferred errors. Two files can each declare `Failure.Empty`. A handler can distinguish them by their qualified names, such as `first.Failure.Empty` and `second.Failure.Empty`.

## Propagating errors with `try`

At each call that can fail, explicitly propagate the error or handle it.

To propagate the error to the caller, use `try`. If the call fails, the current function fails with the same error. Otherwise, `try` returns the value.

```fa
type ApiError = Errors { AuthenticationError }
function loadScore = (status: Integer): Integer throws ApiError =>
	if status == 401 { throw ApiError.AuthenticationError } else { 42 }

function printScore = (status: Integer) throws ApiError => {
	let score = try loadScore(status)
	console.log("Your score is: {score}")
}

try printScore(200) -- Your score is: 42
```

Use `try` in a function whose signature covers the propagated errors, at the top level of a [standalone file](/architecture/overview#standalone-files) or in a test. An error escaping the top level ends the program. An error escaping a test fails that test.

A call that can fail without a covering `try` or `catch` is a compile error.

```fa
type ApiError = Errors { AuthenticationError }
function loadScore = (): Integer throws ApiError =>
	throw ApiError.AuthenticationError

function printScore = () => {
	let score = loadScore() -- error: E-ERR-3
	console.log(score)
}
```

Write `try loadScore()`. Fa has no postfix `?` operator for propagating errors.

With [asynchronous functions](/advanced/concurrency), write `try` before `await`.

```fa
let user = try await fetchUser(id)
```

The `try` covers the whole expression on its right. In `try parse(read(path))` it propagates errors from both `read` and `parse`. Before an assignment it covers the target and the value. For example, an index or a key can be missing.

```fa
function update = (index: Integer, key: String)
	throws IndexError | KeyNotFound
=> {
	mutable scores = [2, 4]
	mutable counts: Map<String, Integer> = [("x", 1)]
	try scores[index] = 0
	try counts[key] += 1
	console.log(scores, counts)
}

try update(0, "x") -- [0, 4] [("x", 2)]
```

## Handling errors with `catch`

Use `catch` to bind the error to a name and evaluate an expression that replaces the failed value. Use `_` when you need only the fallback.

```fa
type ApiError = Errors { AuthenticationError }
function loadScore = (): Integer throws ApiError =>
	throw ApiError.AuthenticationError

let score = loadScore() catch _ => 0
console.log("Your score is: {score}") -- Your score is: 0
```

The `catch` covers every failing call of its left operand. In `parse(read(path)) catch error => fallback`, it handles the errors of `read` and `parse`. The type of `error` is the union of their error types. The handler extends as far right as possible, like the body of a lambda. A handler written with braces is a block.

The handler's value has the type of the left operand when it fits (`text[index] catch error => "?"` is a `String`), like the branches of an [`if`](/control-flow/conditionals). Writing `try` and `catch` on the same expression is an error. So is writing `try` inside the left operand of a `catch` because that `catch` would handle the errors that `try` means to propagate.

A `try` or `catch` on an expression that cannot fail produces a warning. This lets code keep compiling when a function it calls stops failing.

Inside a handler, `return`, `throw`, `break` and `continue` act on the enclosing function or loop. The name bound by `catch` exists only inside the handler. See [order of operations](/operations/arithmetic#order-of-operations).

To handle each kind of error differently, use a `when` expression. The compiler checks that every error is covered. Qualify members with their type, as in `ApiError.TimeoutError`, and bind their data with `as`. Here `fetchScore` simulates a failure so you can exercise each branch.

```fa
type ApiError = Errors {
	AuthenticationError
	TimeoutError = { duration: Integer }
	NetworkError = { message: String }
}

function fetchScore = (failure: ApiError): Integer throws ApiError =>
	throw failure

function printScore = (failure: ApiError) => {
	let score = fetchScore(failure) catch error => when error is {
		ApiError.AuthenticationError => 0
		ApiError.TimeoutError as { duration } => {
			console.log("Timeout after {duration} seconds")
			return
		}
		ApiError.NetworkError as { message } => {
			console.log("Network error: {message}")
			return
		}
	}
	console.log("Your score is: {score}")
}

printScore(ApiError.TimeoutError { duration = 30 }) -- Timeout after 30 seconds
```

A handler can also recover from one error and throw the others again. Declare exactly the remaining errors in the signature.

```fa
type ApiError = Errors { AuthenticationError, TimeoutError, NetworkError }
function fetchScore = (failure: ApiError): Integer throws ApiError =>
	throw failure

function printScore = (failure: ApiError)
	throws ApiError.AuthenticationError | ApiError.NetworkError
=> {
	let score = fetchScore(failure) catch error => when error is {
		ApiError.TimeoutError => 0
		else => throw error
	}
	console.log("Your score is: {score}")
}

try printScore(ApiError.TimeoutError) -- Your score is: 0
printScore(ApiError.NetworkError) catch error => console.log(error)
-- ApiError.NetworkError
```

Only a `Boolean` can serve as an `if` condition. Use `try` or `catch` for failure.

## Stops

A failed runtime check can indicate a programming mistake that the caller cannot recover from. The program **stops** in these cases.

- an integer operation overflows with [overflow checks](/operations/arithmetic#overflow) enabled,
- an `assert` is false outside of a test,
- the call stack overflows, or memory runs out.

Every build evaluates `assert`. After it, the rest of the block knows that its condition is true, like after an early exit.

A stop prints `stop: ` followed by the reason and source location on standard error.

```text
stop: integer overflow: 300 doesn't fit in UInt8
  at main.fa:12:7
```

When the call stack overflows or memory runs out, the reason is `stack overflow` or `out of memory`. These failures have no source location because they depend on the limits of the engine running the program. An optimized native build can turn a recursive call into a loop, which never overflows the stack.

A stop ends the program with exit code `101`. Fa code cannot catch, throw or declare a stop. In a test, a stop fails the test and the runner goes on with the next test file.

```fa
function add = (x: UInt8, y: UInt8): UInt8 => x + y
console.log(add(200, 50)) -- 250
-- With overflow checks enabled, add(200, 100) would stop the program.
```

For a recoverable failure use `checkedAdd`, which throws `ArithmeticError`. For a wrapping result use `wrappingAdd`. See [numbers](/values/numbers#overflow).

## Errors and optionals

A function can return an [optional](/values/optionals) and also fail. Handle or propagate errors with `catch` or `try`. Use `?.` and `??` on the successful result.

### Choosing between errors and optionals

Use an **optional** for expected absence, such as a search that found nobody. Use an **error** when something went wrong and the caller may want to know why. For example, a directory can be unavailable even when the user exists.

```fa
type DirectoryError = Errors { Unavailable }
type User = { name: String }
function findUser = (id: Integer): User? throws DirectoryError => {
	if id < 0 { throw DirectoryError.Unavailable }
	if id == 12 { return User { name = "Ada" } }
	none
}

function name = (id: Integer): String throws DirectoryError =>
	(try findUser(id))?.name ?? "anonymous"

console.log(try name(0))                   -- anonymous
console.log(name(-1) catch _ => "offline") -- offline
```

:::implementation
## Implementation details

The [checker](../../design/checker.md#525-errors) computes the error members that can leave a body. `Error` covers the built-in errors and the errors declared in the checked files, including [local declarations and concrete generic instances](../../conformance/level-2/generics/error-values.fa). The checker [reserves their positions](../../design/checker.md#73-methods-alternatives-and-literals) before checking a match. [Members declared in different files](../../conformance/modules/level-2/error-origins/) retain distinct identities even when their printed names match. A handler begins with the facts from all paths that can reach it. A rethrow after a partial match carries the remaining alternatives.

A [stored function](../../conformance/level-2/throwing-functions.fa) carries its possible errors in the function type. An indirect call contributes those errors to the enclosing handler or function. A [failing callback](../../conformance/level-2/callback-errors.fa) interrupts the collection operation at the first failure.

The [IR](../../design/intermediate-representation.md#34-failures) distinguishes a failed call or a `throw` from a stop. Uncaught errors print their Fa representation on standard error and exit with status 1. A stop exits with status 101. A handler cannot recover a stop.

The interpreter propagates a tagged error to the nearest handler. JavaScript wraps each thrown Fa value in the same [failure constructor](../../design/javascript-output.md#36-failures). A generated handler rethrows anything outside that constructor. See the [failure programs](../../conformance/level-1/errors/).

A [failed call](../../conformance/level-3/destroy/throw.foreign.fa) leaves the handler with the values still live at the failure point. A [move before a throw](../../conformance/level-3/moves/handler-error.fa) stays effective. Native code returns the [address of the error](../../design/native-code.md#failures) apart from the result. Task failures and cancellation come at level 5.
:::
