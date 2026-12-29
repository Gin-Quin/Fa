# Implementing a web server

This guide builds a small JSON API with [`std.http`](/operations/http), and shows how Fa's features fit together in a server.

## A minimal server

```fa
-- application/main.fa
use { Server, Response, ServerError } = std.http

export async function = () throws ServerError => {
	mutable server = Server { port = 3000 }

	server.get("/health", (_request) => Response.text("ok"))

	try await server.listen((port) => console.log("http://localhost:{port}"))
}
```

`listen` answers until the program stops. The network can't block on JavaScript targets (see [blocking calls](/advanced/concurrency#blocking-calls-and-targets)), so the entry function is `async`, and awaits it.

A handler has the type `async (request: Request) => Response`: it may await, and a lambda passed to `server.get` is async because its expected type is. The snippets below register routes the same way, in the entry function, before `listen`.

```bash
fa run
```

Target `bun` during development, and `native` for deployment:

```fa
-- package.fa
export = {
	name = "api"
	version = "0.1.0"
	targets = ["bun", "native"]
}
```

## Typed request and response bodies

Types are the schema. `Json.parse`, from `std.json`, reads the type you expect from the context, and either returns a value of that type or throws a `JsonError`. The body of a request is [`Bytes`](/values/bytes#input-and-output), which `Json.parse` reads directly (`request.readText()` decodes it into a `String`):

```fa
-- application/handleCreateUser.fa
use { createUser, toResponse } = folder
use { Request, Response } = std.http
use { Json } = std.json

type CreateUser = {
	name: String
	email: String
	age: Integer<min = 0, max = 150>?
}

export async function = (request: Request): Response => {
	let body: CreateUser = Json.parse(request.body) catch error => {
		return Response.badRequest(error.message)
	}

	let user = await createUser(body) catch error => return toResponse(error)

	return Response.json(user, status = 201)
}
```

```fa
server.post("/users", folder.handleCreateUser)
```

The range on `age` is enforced by the parser: a payload with `"age": 200` is rejected before your handler runs, with no validation code of your own.

`catch` handles a failure where it happens. Here, each `catch` turns the error into a response and returns it from the handler: `createUser` stores the user, for example [in a file](/operations/files). It throws an `ApiError`, which `toResponse` (below) turns into a response.

A missing field takes its default value, freshly built for each object, even when the field is optional. Without a default, a missing optional field is `none`; another missing field is a `JsonError`.

Named union members carry a `"type"` property with their member name: `{ "type": "Circle", "radius": 1 }`. A member without data is `{ "type": "Point" }`. Non-object data, or an object with its own `type` field, goes under `"value"`; a literal member stays the literal. An unknown tag is a `JsonError` listing the accepted members.

### JSON and graph owners

Converting a type containing explicit [links](/advanced/relations#links-without-a-reverse-side) to JSON is a compile-time error, including a complete owner: silently omitting edges or recursively following cycles would change the data. Use an explicit data type containing node identifiers and ordered adjacency lists. Validate every identifier when rebuilding links, and publish only the resulting complete owner. Generic printing, equality and hashing omit link fields; that observation rule does not authorize a JSON conversion.


## Errors are part of the signature

A handler returns a `Response`, so every failure has to be turned into one. This is the point where Fa's error model pays off: the compiler will not let you forget a case.

```fa
type ApiError = Errors {
	NotFound = { resource: String, id: Integer }
	Unauthorized
	Conflict = { message: String }
}

function toResponse = (error: ApiError): Response => when error is {
	ApiError.NotFound as { resource, id } => {
		Response.json({ error = "{resource} {id} not found" }, status = 404)
	}
	ApiError.Unauthorized => {
		Response.json({ error = "unauthorized" }, status = 401)
	}
	ApiError.Conflict as { message } => {
		Response.json({ error = message }, status = 409)
	}
}

async function loadUser = (id: Integer): User throws ApiError.NotFound => {
	let content = await File.read("users/{id}.json") catch _error => {
		throw ApiError.NotFound { resource = "user", id }
	}
	Json.parse(content) catch _error => {
		throw ApiError.NotFound { resource = "user", id }
	}
}

server.get("/users/{{id}}", (request) => {
	let id = Integer.parse(request.parameters.get("id") ?? "") catch _error => {
		return Response.badRequest("id must be a number")
	}
	let user = await loadUser(id) catch error => return toResponse(error)

	return Response.json(user)
})
```

`loadUser` declares `throws ApiError.NotFound`: a caller cannot ignore it, and must either propagate it with `try` or handle it with `catch`. `when` is exhaustive, so adding a member to `ApiError` makes `toResponse` fail to compile until you handle it.

Note the route: `{` starts an interpolation in a string, so the literal braces of the route pattern are written `{{id}}`.

## Middleware by composition

Middleware is [function composition](/functions/function-composition): each step returns its input enriched with new fields, and the type system enforces the ordering. Object types are composed by spread, and objects are enriched by spread too. A step only borrows its input, so it [copies](/advanced/memory-management#copies-moves-unique-values-and-shared-handles) what it keeps:

```fa
type Timestamp = { timestamp: Integer }
type Authenticated = { user: User }

function addTimestamp = (request: Request): { ...Request, ...Timestamp } => {
	return { ...copy request, timestamp = std.time.now() }
}

function authenticate = (
	request: { ...Request, ...Timestamp }
): { ...Request, ...Timestamp, ...Authenticated }
	throws ApiError.Unauthorized
=> {
	let token = request.headers.get("authorization") ?? ""
	let user = try verifyToken(token)

	return { ...copy request, user }
}

function showProfile = (request: { ...Request, ...Authenticated }): Response =>
	Response.json({ greeting = "Hello, {request.user.name}" })

function profile = addTimestamp then authenticate then showProfile

server.get("/me", (request) => {
	profile(request) catch error => toResponse(error)
})
```

Putting `showProfile` before `authenticate` is a compile error, because its parameter needs a `user` field that nothing has added yet. The composition `profile` can fail with the errors of its steps, here `ApiError.Unauthorized`, which the route handles with `catch`.

## Requirements for ambient values

A database transaction or a request id is genuinely ambient. Rather than threading it through every function as an argument, declare it as a [requirement](/advanced/requirements) with `requires`, and give it a value with `provide`:

```fa
type Database = {
	connection: Connection
}

function placeOrder = (body: String): Order
	throws ApiError
	requires database: Database
=> {
	-- uses `database.connection`, and so can every function it calls
	...
}

server.post("/orders", (request) => {
	mutable transaction = pool.begin() -- `pool`: a module-level connection pool

	provide Database = { connection = transaction.connection }

	let order = placeOrder(request.readText()) catch error => {
		return toResponse(error)
	}

	transaction.commit()

	return Response.json(order, status = 201)
}) -- the transaction is rolled back here if it was not committed
```

`placeOrder` receives the `Database` without it being passed at the call site: requirements are matched by type. Its signature still says that it needs one, and the compiler rejects any call path where no `Database` has been provided.

The handler is stored by the server, so it can't capture a provided value: it provides the `Database` itself, for each request. It can use `pool` because a connection pool is a [thread-safe](/advanced/concurrency#thread-safety-and-synchronization) type, like a `Mutex`: its methods don't declare `mutates`, so any handler can call them. A handler can't change an ordinary value of the module. `Mutex` arrives with threads, at level 7 of the compiler.

## Concurrency

An `async function` can `await`. `start` runs a call in the background and returns a `Task`, so several loads can run at the same time:

```fa
async function showDashboard = (request: Request): Response => {
	let userId = request.parameters.get("userId") ?? ""

	let profileTask = start loadProfile(userId)
	let ordersTask = start loadOrders(userId)
	let notificationsTask = start loadNotifications(userId)

	let profile = await profileTask catch error => return toResponse(error)
	let orders = await ordersTask catch error => return toResponse(error)
	let notifications = await notificationsTask catch error => {
		return toResponse(error)
	}

	return Response.json({ profile, orders, notifications })
}

server.get("/dashboard/{{userId}}", showDashboard)
```

Async in Fa is colorless: `loadProfile` and the others are ordinary `async` functions, and the caller decides whether to block, `await` or `start` them. See [concurrency](/advanced/concurrency).

Tasks are structured: if `profileTask` fails, the handler returns early, and the two other tasks are cancelled when they leave their scope. Nothing keeps running for a request that has already been answered.

## Reactive server state

Reactivity is not only for user interfaces. Use it to keep derived state consistent:

```fa
state configuration = loadConfiguration()

derived poolSize = configuration.database.connections

watch {
	connectionPool.resize(poolSize)
}
```

Reloading the configuration resizes the pool, with no callback wiring. See [reactivity](/advanced/reactivity).

## Routes from the file system

Generate routes at compile time, so they cost nothing at startup. Here, every file of a `public/` folder is embedded in the binary and served at its own route:

```fa
static publicFiles = @readDirectory("public")

@for file in publicFiles {
	server.get("/{file.name}", (_request) => {
		Response.text(@readFile(file.path))
	})
}
```

`publicFiles` is a `static` value: it exists only at compile time. `@readDirectory` returns the entries of the folder sorted by name, each with a `name`, a `path` (relative to the folder of the file that reads it) and an `isDirectory` flag. `@for` unrolls the loop into one `server.get` call per file, with the content of the file as a constant. See [metaprogramming](/advanced/metaprogramming).

## Testing

Handlers are ordinary functions, so they test without a running server. [`server.handle(request)`](/operations/http#testing-a-server) also tests the routes, without any connection:

```fa
-- application/handleCreateUser.test.fa
use { handleCreateUser } = folder
use { Request } = std.http

test "rejects a malformed body" {
	let request = Request { body = "{{ not json".toUtf8() }
	let response = await handleCreateUser(request)

	assert response.status == 400
}
```

A handler that `requires` a value is tested by providing one with `provide`, for example an in-memory `Database`. See [testing](/architecture/testing).

## Deploying

```bash
fa build --target=native
```

The binary in `build/native/` has no runtime dependency: no Node, no interpreter, no shared libraries beyond libc. Deploy it as it is, or in a scratch container.

A WebAssembly target, for edge runtimes, is planned.
