# What TypeScript can't do, but Fa can

TypeScript is JavaScript with types, and its types disappear when it compiles. Fa compiles to JavaScript too, but it is a language of its own, so its compiler can do much more than remove types. Here are six things you can do in Fa that TypeScript can't, even when the target is the same JavaScript.

TypeScript follows one strict rule: the JavaScript that comes out is the JavaScript you wrote, without the types. This rule is the reason for its success. You can add TypeScript to any project, one file at a time, and use every JavaScript library. But it is also its limit. TypeScript can check what your code does, it can never change it. It can't run code while compiling, it can't keep a type for runtime, and it can't generate two versions of a function.

Fa doesn't have this rule. It builds for Bun, Node and the browser, and also for native code and WebAssembly. Its compiler decides what the output looks like. This article shows what this freedom buys you, with examples in both languages.

1. **Colorless async**: one function, called with or without `await`.
2. **Metaprogramming**: move work from runtime to build time, and read the shape of your types.
3. **Type functions**: compute types with the language you already know.
4. **Generics that take values**: a generic parameter can depend on another one, and be used in the code.
5. **Built-in reactivity**: no extra compiler, no proxies.
6. **Function composition**: typed plugins that depend on each other.

## 1. Colorless async

### What is the color of a function?

In 2015, Bob Nystrom wrote a famous essay: [What Color is Your Function?](https://journal.stuffwithstuff.com/2015/02/01/what-color-is-your-function/). He describes a language where every function is either red or blue, with one rule: a blue function can't call a red function. Only a red function can.

This language is JavaScript. Red functions are `async` functions. An `async` function returns a `Promise`, and the only way to get the value inside is `await`, which is only allowed in another `async` function. So when a function deep in your code becomes `async`, its caller must become `async`, then the caller of the caller, up to the top of the program.

The other way to deal with colors is to write everything twice. Node does it for its file system:

```ts
import { readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";

function loadSettingsSync(path: string): Settings {
	return JSON.parse(readFileSync(path, "utf8"));
}

async function loadSettings(path: string): Promise<Settings> {
	return JSON.parse(await readFile(path, "utf8"));
}
```

The startup code of a script wants the first one: it has nothing else to do while the file is read. A server wants the second one: it must keep answering other requests while it waits. Same logic, two functions. And every function that calls `loadSettings` has the same problem in turn.

### How Fa solves it

In Fa, `async` doesn't mean "this function returns a promise". It means "this function *may* wait". The caller decides how to call it:

```fa
use { File } = std.fs
use { Json } = std.json

type Settings = { port: Integer, debug: Boolean }

async function loadSettings = (path: String): Settings => {
	let defaults = Settings { port = 8080, debug = false }
	let text = await File.readText(path) catch _error => return defaults
	Json.parse(text) catch _error => defaults
}
```

```fa
-- 1. Blocking: wait for the result, like readFileSync
let settings = loadSettings("settings.json")

-- 2. Awaited: the other tasks keep running while the file is read
let settings = await loadSettings("settings.json")

-- 3. Started: run it in the background, and get the result later
let task = start loadSettings("settings.json")
```

The return type is `Settings` in the three cases, never a `Promise<Settings>`. The compiler generates the versions you use, and only those. On Bun and Node, the blocking version is a plain JavaScript function that calls `readFileSync`, and the awaited version is an `async` function that calls `readFile`. Each library function is written once, and the user of the library picks the color at the call.

`async` also stops going up the call chain. A function without `async` that calls `loadSettings` without `await` simply blocks. You make a caller `async` only when you want it to let other tasks run while it waits.

Some things can't block on some targets: in the browser, a network request can only be awaited. Fa knows it, because whether a function can be called blocking is part of its type. So the mistake is caught by the compiler, not by your users:

```
error[CONC010]: `fetchData` can't be called blocking on target `web`: fetchData → std.http.get (blocking only on `native`); use `await fetchData(…)` or `start fetchData(…)`
```

There is a performance bonus too. In JavaScript, every call of an `async` function creates a `Promise`, and every `await` waits for the next turn of the event loop, even when the value is already there. In Fa, the blocking version has none of that: it is a plain function call.

## 2. Metaprogramming: do the work at build time

TypeScript can't run your code while it compiles. When a project needs work at build time, it uses another tool: a code generator (`prisma generate`, GraphQL Codegen), a plugin for the bundler, or a script in `package.json`. Or the work is simply done at runtime, at every start of the program, in every browser that loads the page.

Fa runs Fa at compile time. A `static` value is computed by the compiler, and `@` calls a function at compile time:

```fa
static settings = @parseJson(@readFile("settings.json"))

@if settings.debug {
	enableVerboseLogs()
}
```

When `debug` is `false`, the `@if` block is not in the output at all. When it is `true`, the output contains only the call: no JSON parsing, no file reading, no condition.

Any pure function can be called at compile time, with the same syntax and the same semantics as at runtime. There is no macro language to learn. Here, the "About" page of a website is rendered once, while compiling:

```fa
static aboutPage = @renderMarkdown(@readFile("about.md"))
```

`renderMarkdown` is an ordinary Fa function. The browser receives the HTML as a string. The Markdown parser itself is not in the bundle, since nothing calls it at runtime. When `about.md` changes, the compiler knows it: every file read at compile time is an input of the build.

### Full type reflection: an ORM

Reflection is where the difference is biggest. A TypeScript type doesn't exist at runtime, so a library can't read it. This is why every TypeScript ORM asks you to describe your tables in another way. With Drizzle, you write the schema as values, and get the type from them:

```ts
const users = sqliteTable("users", {
	id: integer("id").primaryKey(),
	name: text("name").notNull(),
	isAdmin: integer("is_admin", { mode: "boolean" }).notNull(),
});

type User = typeof users.$inferSelect;
```

With TypeORM, you write decorators that store metadata at runtime. With Prisma, you write a schema in another language, and run a generator. In each case, the SQL of a query is built at runtime, each time the query runs.

In Fa, `@typeToSchema` turns any type into an ordinary value at compile time: its name, its fields, their types and their defaults. So you write your type the normal way, and the ORM reads it:

```fa
type User = {
	id: Integer
	name: String
	isAdmin: Boolean
}

static createUsers = @createTable("User", @typeToSchema(User))

database.run(createUsers)
insert(database, ada)
```

`createTable` and `insert` are ordinary Fa functions, about forty lines in total, that read the fields of the schema and write SQL. They run while compiling, so here is what reaches JavaScript: two constant strings, and no schema at all.

```js
database.run("CREATE TABLE User (id INTEGER, name TEXT, isAdmin BOOLEAN)");
database.run(
	"INSERT INTO User (id, name, isAdmin) VALUES (:id, :name, :isAdmin)",
	ada,
);
```

And when one of these functions throws at compile time, the error becomes a compile error. Add a `tags: Array<String>` field to `User`, and the build stops with `The field tags can't be stored in a column`.

The guide [Building an ORM with type reflection](/guides/build-an-orm) writes this ORM step by step. The same approach gives you validators, JSON decoders, forms or API clients, generated from your types, with no generator to run.

## 3. Type functions: one language for values and types

TypeScript has a powerful type system, but it is a second language. It has no `if`: it has conditional types (`A extends B ? C : D`). It has no loops: it has recursion and mapped types. It has no variables: it has `infer`. And it can't call any of your functions.

Say the database of the ORM uses `snake_case` columns, so a row of `User` has an `is_admin` field. In TypeScript, the type is a puzzle of template literals:

```ts
type SnakeLetter<Letter extends string> =
	Letter extends Uppercase<Letter> ? `_${Lowercase<Letter>}` : Letter;

type SnakeCase<Text extends string> =
	Text extends `${infer Head}${infer Tail}`
		? `${SnakeLetter<Head>}${SnakeCase<Tail>}`
		: Text;

type SnakeCaseKeys<Entity> = {
	[Key in keyof Entity as SnakeCase<Key & string>]: Entity[Key];
};

type UserRow = SnakeCaseKeys<User>;
```

And since this type can't run, you still need the same logic again as a JavaScript function, to convert the rows at runtime. Two versions of one rule, which can drift apart.

In Fa, a type with parameters is a **type function**: it runs at compile time, and it can use `if`, `when`, `do`, and call your ordinary functions with `@`. So the rule is written once:

```fa
function snakeCase = (name: String): String => {
	mutable result = ""
	for character in name.characters() {
		let lower = character.toLowerCase()
		if lower != character {
			result += "_"
		}
		result += lower
	}
	result
}

function snakeCaseFields = (schema: Schema): Schema => when schema is {
	Schema.Named as { definition } => snakeCaseFields(definition)
	Schema.Object as { properties } => Schema.Object {
		properties = properties.map((field) => SchemaProperty {
			...copy field
			name = snakeCase(field.name)
		})
	}
	else => copy schema
}

type Row<Entity> = TypeFromSchema<@snakeCaseFields(@typeToSchema(Entity))>

type UserRow = Row<User>
-- { id: Integer, name: String, is_admin: Boolean }
```

`snakeCase` is the function the program calls at runtime on column names, and the function the compiler calls to build `UserRow`. `TypeFromSchema` turns the schema back into a type.

A type function can also branch on values, which TypeScript can't do, since it can't compare two numbers in a type:

```fa
type Storage<size: Integer<min = 0>> = if size <= 255 { UInt8 } else { UInt64 }

type Small = Storage<100> -- UInt8
```

## 4. Generics that take values

In TypeScript, a generic parameter is always a type, and it is erased. In Fa, a generic parameter whose name starts with a lowercase letter receives a **value** known at compile time. It can be constrained by the parameters before it, and the code can use it.

Back to the ORM: we want to create indexes on some fields of a table. The fields must exist on the type of the row. In TypeScript, the type can check the names, but it is erased, so you also pass the names at runtime, and the table name too:

```ts
function createIndexes<Row, Key extends keyof Row & string>(
	table: string,
	keys: Key[],
): string[] {
	return keys.map(
		(key) => `CREATE INDEX ${table}_${key} ON ${table} (${key})`,
	);
}

createIndexes<User, "email" | "name">("User", ["email", "name"]);
```

In Fa, `indexes` is a generic parameter, whose constraint depends on the first one, `Row`: it must be a set of keys of `Row`.

```fa
function createIndexes = <Row, indexes: Keys<Row>>(): Array<String> => {
	static table = @typeToString(Row)
	mutable queries: Array<String> = []
	@for key in indexes {
		queries.push("CREATE INDEX {table}_{key} ON {table} ({key})")
	}
	queries
}

createIndexes<User, { email, name }>()
createIndexes<User, { phone }>() -- error: `phone` is not a key of `User`
```

The keys are written once. `@for` unrolls the loop at compile time, so the output is two `push` calls of two constant strings.

The same works for numbers, and the constraints can compute with them. A matrix knows its size, so reading outside of it doesn't compile:

```fa
type Matrix<Element, rows: Integer, columns: Integer> = {
	values: Array<Element>

	function get = (
		self
		row: Integer<min = 0, max = rows - 1>
		column: Integer<min = 0, max = columns - 1>
	) => self.values[row * columns + column]
}

type Transform = Matrix<Float, 4, 4>

transform.get(3, 0) -- valid
transform.get(4, 0) -- error: `row` must be between 0 and 3
```

TypeScript can't write `rows - 1` in a type: its types don't do arithmetic.

## 5. Built-in reactivity

JavaScript has no reactivity, so every framework adds its own, and each way has a cost:

- **React** runs your component again on every change, and compares a virtual DOM to find what changed. You list the dependencies of your effects by hand, and a missing one is a bug no compiler sees.
- **Svelte** adds a compiler on top of JavaScript. Its files are not TypeScript files, and need their own tools.
- **Vue, MobX and Solid** wrap your values in proxies or getter functions. Every read goes through the proxy, and a destructured value silently loses its reactivity.

In Fa, reactivity is part of the language:

```fa
type Item = { name: String, price: Float, quantity: Integer }

state items: Array<Item> = []
derived total = items.map((item) => item.price * Float(item.quantity)).sum()

watch {
	console.log("Total: {total}")
}

items.push(Item { name = "Book", price = 12.0, quantity = 2 })
-- the `watch` block runs again, and logs "Total: 24"
```

`state` declares a value that can be observed, `derived` a value computed from it, and `watch` a block that runs again when what it reads changes. Dependencies are never listed by hand: Fa records what each block reads.

The difference with a library is that the compiler uses the static types. It knows which places are reactive, so:

- it adds the tracking code to the reads and writes of reactive values only. Everything else compiles to plain JavaScript, with no proxy and no wrapper,
- tracking is fine-grained, by path: a `watch` block that reads `items.length` doesn't run again when the price of an item changes,
- a copy is a plain value, and a reference stays reactive, and the type system knows which one you have,
- mistakes are compile errors: two `derived` values that depend on each other, a `derived` value that logs or writes something, or a `watch` block that writes a value it reads.

```fa
derived a = b + 1
derived b = a + 1 -- error: cyclic dependency between `a` and `b`
```

And since it is not tied to a user interface, it works on the server too, to keep a cache or a connection pool in sync with the settings.

## 6. Function composition: plugins that depend on each other

Say you write a server library, and its users extend the application with plugins. Each plugin receives what the previous ones built, and adds something: the configuration, then a database that reads the configuration, then a router that uses the database. The natural API is a list:

```ts
startServer([loadConfig, addDatabase, addRouter]);
```

But TypeScript can't type this list. A `Plugin[]` loses the link between two plugins: each one would receive `any`. To keep it, you write one type per length of the list:

```ts
type Plugins1<App> = [() => App];
type Plugins2<P1, App> = [() => P1, (p1: P1) => App];
type Plugins3<P1, P2, App> = [() => P1, (p1: P1) => P2, (p2: P2) => App];
// ... and so on, up to a length you hope nobody will reach
```

Then one overload of `startServer` per type. This is not a rare problem: the `pipe` function of fp-ts has about twenty overloads written this way, and the one of RxJS stops typing its operators after nine.

The other way out is to give up the list, and nest the calls in a function:

```ts
startServer(() => addRouter(addDatabase(loadConfig())));
```

This is typed, for any number of plugins. Function composition in Fa is the same idea, built into the language, and it does a few things that nested calls can't.

### How Fa does it

In Fa, `first then second` creates a function that calls `first`, then gives its result to `second`. So the plugins are ordinary functions:

```fa
type Config = { databaseUrl: String, port: Integer }
type WithDatabase = { ...Config, database: Database }
type WithRouter = { ...WithDatabase, router: Router }

function loadConfig = () => Config { databaseUrl = "app.db", port = 3000 }

function addDatabase = (app: Config) => WithDatabase {
	...app
	database = connect(app.databaseUrl)
}

function addRouter = (app: WithDatabase) => WithRouter {
	...app
	router = createRouter(app.database)
}

function createApp = loadConfig then addDatabase then addRouter
```

The library takes the composition, which is a single function, and only asks its result to have a `port` and a `router`:

```fa
async function startServer = <App: { port: Integer, router: Router }>(
	createApp: async () => App
) => {
	let app = await createApp()
	app.router.listen(app.port)
}

await startServer(createApp)
```

Every mistake is a compile error:

```fa
await startServer(loadConfig then addRouter)
-- error: `addRouter` expects a `WithDatabase`, but receives a `Config`

await startServer(loadConfig then addDatabase)
-- error: a `WithDatabase` has no field `router: Router`
```

### What composition adds to nested calls

- **It reads in order.** `loadConfig then addDatabase then addRouter` lists the plugins in the order they run. Nested calls read from the inside out.
- **It stays a list.** A composition remembers its steps, and a range takes a part of it. In a test, skip `loadConfig` and start from a configuration of your own:

  ```fa
  function createTestApp = createApp[1..] -- (app: Config) => WithRouter

  let app = await createTestApp(Config { databaseUrl = ":memory:", port = 0 })
  ```

  A function that nests calls is closed: you can't take a part of it.
- **The effects follow.** Make `addDatabase` `async`, and the composition becomes `async`: `startServer(createApp)` doesn't change, since `startServer` takes an `async () => App`, which also accepts a function that never waits. In TypeScript, the lambda becomes `async () => addRouter(await addDatabase(loadConfig()))`, and `startServer` must accept a promise. Errors follow too: if `addDatabase` throws a `DatabaseError` and `addRouter` a `RouteError`, the composition `throws DatabaseError | RouteError`. TypeScript doesn't type errors at all.

### Why TypeScript can't

TypeScript could add a `pipe` helper, but a helper is a function that takes a list of functions, and this brings back the overloads. Fa can do it because `then` is an operator of the language, and it is **binary**: it checks two functions at a time. `a then b then c` is `(a then b) then c`, so a chain of any length is checked step by step, and there is no length to plan for.

## The price of the rule

TypeScript's rule, "only add types to JavaScript", is a good rule for TypeScript. It made it possible to type the existing JavaScript of the world.

But it means that every feature of this article must live outside the language: in a code generator, a bundler plugin, a framework with its own compiler, or a runtime library that pays for its work at every call. Fa has no such rule. Its compiler sees the whole program, with its types, so it can generate the blocking and the awaited version of a function, run your code at build time, keep the shape of your types, and track your reactive values without proxies. And it still outputs JavaScript.
