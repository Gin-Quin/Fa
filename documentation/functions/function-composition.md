# Function Composition

Function composition combines several functions into a single one. In Fa, functions are composed with the `then` keyword.

## Basic composition

`first then second` creates a new function that calls `first`, then passes its result to `second`. Functions are applied from left to right, in the order you read them. Composing calls nothing: it only builds a new function.

```fa
-- Define some simple functions
function increment = (x: Integer): Integer => x + 1
function double = (x: Integer): Integer => x * 2
function square = (x: Integer): Integer => x * x

-- Compose functions
function incrementAndDouble = increment then double

-- Use the composed function
let result = incrementAndDouble(3) -- equivalent to double(increment(3)), 8

-- Extend the composition with another function
function incrementAndDoubleAndSquare = incrementAndDouble then square

let result2 = incrementAndDoubleAndSquare(3) -- 64
```

`then` binds more loosely than the arithmetic, comparison and logical operators and `??`, so `a then b then c` never needs parentheses. Only the prefix keywords (`try`, `await`, `start`, `return`...) and `catch` bind more loosely (see [precedence](/reference/language-reference#precedence)).

## Type safety

Function composition is type-safe: the return type of each function must be accepted by the parameter of the next one.

- The first function can have any parameters: they are the parameters of the composition, with their names and defaults.
- Each following function receives one argument: it has exactly one parameter without a default value.
- The composition returns what the last function returns.

With [contracts](/functions/contracts#adapting-a-function), each step must also establish the next step's preconditions. The caller supplies the first step's preconditions.

```fa
function stringLength = (text: String): Integer => text.length
function toText = (n: Integer): String => n.toString()

-- Valid composition: Integer -> String -> Integer
function getDigitCount = toText then stringLength

let count: (Integer) => Integer = getDigitCount
console.log(count(123)) -- 3
```

```fa
function stringLength = (text: String): Integer => text.length
-- The second step expects String but receives Integer.
function invalid = stringLength then stringLength -- error
```

## Errors in a composition

Each step can throw [errors](/values/errors). The composed function declares the union of those errors. It stops at the first error and skips the remaining steps.

```fa
type User = { score: Integer }
type DatabaseError = Errors { missing }
type ApiError = Errors { unavailable }

function loadUser = (id: Integer): User throws DatabaseError =>
	if id < 0 { throw DatabaseError.missing } else { User { score = id } }

function loadScore = (user: User): Integer throws ApiError =>
	if user.score == 0 { throw ApiError.unavailable } else { user.score }

-- (id: Integer) => Integer throws DatabaseError | ApiError
function loadUserScore = loadUser then loadScore
let score = loadUserScore(42) catch _ => 0
console.log(score) -- 42
```

A step receives only the successful result of the previous step. To recover in the middle of a chain, handle the error in a function of its own. Here `loadScoreOrZero` handles `ApiError`. The composition can still throw `DatabaseError`.

```fa
type User = { score: Integer }
type DatabaseError = Errors { missing }
type ApiError = Errors { unavailable }

function loadUser = (id: Integer): User throws DatabaseError =>
	if id < 0 { throw DatabaseError.missing } else { User { score = id } }

function loadScore = (user: User): Integer throws ApiError =>
	if user.score == 0 { throw ApiError.unavailable } else { user.score }

function loadScoreOrZero = (user: User) => loadScore(user) catch _ => 0
function loadUserScoreOrZero = loadUser then loadScoreOrZero

console.log(loadUserScoreOrZero(0) catch _ => -1) -- 0
console.log(loadUserScoreOrZero(-1) catch _ => -1) -- -1
```

## Effects of a composition

The compiler combines `throws` as shown above. The full rules for effects also describe planned features.

- `throws` covers the union of all errors that can escape.
- `requires` includes every requirement of the steps.
- `mutates` and `invalidates` include the effects of the first function on its parameters and those of every step on module-level values and requirements. A following step receives a temporary value and cannot mutate its parameter.
- A composition is `async` when one of its steps is.

A composition is [pure](/functions/defining-functions#pure-functions) when all its steps are.

## Composition ranges

A composition keeps track of the functions it is made of. You can extract part of it using the [range](/values/ranges) syntax, as you would with an array. This is what makes compositions reusable for migrations, middlewares or plugins.

```fa
-- Define some simple functions
function one = (x: Integer): Integer => x + 1
function two = (x: Integer): Integer => x * 2
function three = (x: Integer): Integer => x - 3
function four = (x: Integer): Integer => x // 4

-- Create a composition of all functions
function oneToFour = one then two then three then four

-- Extract ranges from the composition
function twoToFour = oneToFour[1..]    -- two then three then four
function twoToThree = oneToFour[1..3]  -- two then three
function oneToThree = oneToFour[..=2]  -- one then two then three

-- You can also extract a single function from the composition
function justTwo = oneToFour[1]        -- equivalent to two
```

Ranges follow the usual rule: `..` excludes the upper bound, `..=` includes it.

A composition of compositions is flat: `incrementAndDoubleAndSquare`, built from `incrementAndDouble then square`, has three steps, `increment`, `double` and `square`. A range or an index outside the steps is a compile error, and so is a slice whose steps don't fit together (each step must accept the result of the previous one, as above).

### Slicing needs a known chain

Slicing only works on a function whose composition chain is known at compile time, like a `function` declared with `then`. Once a composition is stored with a plain function type, only its signature is kept: the chain is erased, and slicing is no longer available.

`then` also composes function values known only at runtime. The resulting value has a signature but no chain to slice. Each step is saved when the composition is built.

```fa
function increment = (n: Integer) => n + 1
function apply = (f: (Integer) => Integer): Integer => {
	let add = f then increment
	add(4)
}
console.log(apply(increment)) -- 6
```

A function received as a parameter can be called as a whole. The following attempt to slice it fails with `FN095`.

```fa
function runAll = (pipeline: (Integer) => Integer) => pipeline(1)

-- error FN095, the plain function type carries no chain.
function runFromTwo = (pipeline: (Integer) => Integer) => pipeline[1..](1)
```

## Practical applications

### Middlewares

A middleware can enrich a request before handing it to the next function. Here `log` requires a timestamp. The [generic](/types/generics) composition keeps the fields of the caller’s request, including `user`.

```fa
type Request = { path: String }
type Timed = { ...Request, timestamp: Integer }

function timestamp = <C: Request>(
	request: C
): { ...C, timestamp: Integer } => {
	{ ...request, timestamp = 42 }
}

function log = <C: Timed>(request: C): C => {
	console.log("Logging {request.path} at {request.timestamp}")
	request
}

function handle = timestamp then log
let result = handle({ path = "/users", user = "Ada" })
console.log(result.user, result.timestamp) -- Ada 42
```

A named composition keeps the generic parameters of its first step. At each call the compiler uses the previous result to infer the next step’s type arguments. An explicit specialization such as `timestamp<Request> then log` fixes the first input in advance. A step requiring a field must follow the step that adds it.

### Plugins

A plugin can add a field required by a later plugin. For example, `addRoute` takes the configured application.

```fa
type App = { name: String }
type Configured = { ...App, port: Integer }
type Routed = { ...Configured, route: String }

function configure = (app: App) => Configured { ...app, port = 8000 }
function addRoute = (app: Configured) => Routed { ...app, route = "/home" }

function createApp = configure then addRoute
let app = createApp({ name = "MyApp" })
console.log(app.port, app.route) -- 8000 /home
```

This planned example combines generic composition with ownership and synchronization. Each plugin extends the application it receives.

```fa planned
type App = { name: String, version: String }
type Config = { config: AppConfig }
type Router = { router: AppRouter }
use { Mutex } = std.concurrency
type Database = { database: Mutex<DatabaseConnection> }

-- Core application setup
function setupConfig = <Application: App>(
	app: Application
): { ...Application, ...Config } => {
	{
		...copy app
		config = loadConfiguration()
	}
}

-- Database plugin
function addDatabase = <Application: { ...App, ...Config }>(
	app: Application
): { ...Application, ...Database } => {
	{
		...copy app
		database = Mutex<DatabaseConnection> {
			value = connectToDatabase(app.config.databaseUrl)
		}
	}
}

-- Router plugin
function addRouter = <Application: { ...App, ...Config }>(
	app: Application
): { ...Application, ...Router } => {
	{
		...copy app
		router = createRouter(app.config.routes)
	}
}

-- Compose the application with its plugins
function createApp = setupConfig then addDatabase then addRouter

-- Initialize the application
let app = createApp(App { name = "MyApp", version = "1.0.0" })
-- app now has the `config`, `database` and `router` properties
```

In this planned form, plugins can be added, removed or reordered as long as each receives the fields it needs. Explicit copies preserve independent structure fields. A unique field prevents copying. The `Mutex` is a [shared value](/advanced/concurrency#shared-values), so extending the application copies its handle.

### Data migrations

Composition can describe the successive versions of a data structure:

```fa
type DataV1 = { foo: String }
type DataV2 = { ...DataV1, bar: String }
type DataV3 = { ...DataV1, baz: String }

function migrateToV1 = () => DataV1 { foo = "foo" }

function migrateToV2 = (v1: DataV1) => DataV2 {
	...v1
	bar = "bar"
}

function migrateToV3 = (v2: DataV2) => DataV3 {
	foo = v2.foo
	baz = "baz"
}

function migrate = migrateToV1 then migrateToV2 then migrateToV3

-- Upgrade a v1 object to the latest version
function migrateFromV1 = migrate[1..] -- (v1: DataV1) => DataV3
console.log(migrateFromV1({ foo = "hello" }).baz) -- baz
```

### Data pipelines

Create data processing pipelines by composing transformation functions:

```fa
function filterEven = (numbers: Array<Integer>) =>
	numbers.filter((n) => n %% 2 == 0)
function multiplyByTwo = (numbers: Array<Integer>) => numbers.map((n) => n * 2)
function sum = (numbers: Array<Integer>) =>
	numbers.reduce((total, n) => total + n, 0)

function processNumbers = filterEven then multiplyByTwo then sum

let result = processNumbers([1, 2, 3, 4, 5, 6]) -- [2, 4, 6] -> [4, 8, 12] -> 24
```

### Composing specialized functions

Composition works with any function known at compile time, including functions created by a factory or by a [partial application](/functions/defining-functions#function-expressions):

```fa
function makeGreeter = (greeting: String) =>
	(name: String) => "{greeting}, {name}!"

function helloGreeter = makeGreeter("Hello")
function hiGreeter = makeGreeter("Hi")

function formatBold = (text: String): String => "**{text}**"

function formalGreeting = helloGreeter then formatBold
function casualGreeting = hiGreeter then formatBold

formalGreeting("John") -- "**Hello, John!**"
casualGreeting("Jane") -- "**Hi, Jane!**"
```
