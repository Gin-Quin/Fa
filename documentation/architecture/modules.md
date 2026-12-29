# Modules

Each module exports one thing. Another file can refer to it by its path, such as `folder.format` or `root.reports.format`, or give it a local name with `use`.

## Core principles

1. **One export per module.** The filename gives the export its name. Standalone programs and scripts can omit the export. [Test files](/architecture/testing) export nothing.
2. **Folders are namespaces.** A folder such as `(charts)` groups files without adding a level to the path.
3. **References between modules are explicit.** A file in the same folder follows the same rule as any other module. Adding a file cannot redirect a reference in another file.

## Importing code

Suppose you are writing `summary.fa` in this [package](/architecture/packages).

```
library/
├── format.fa
└── reports/
    ├── format.fa
    ├── summary.fa
    └── (charts)/
        └── bar.fa
```

Both files named `format.fa` export a function. Call either one directly, without an import statement.

```fa
-- library/reports/summary.fa
export function = (amount: Integer): String => {
	let short = folder.format(amount)
	let long = root.format(amount)
	"{short} ({long})"
}
```

`folder.format` always selects `reports/format.fa` here. If you delete it, that reference becomes an error. `root.format` still selects `library/format.fa`.

### Import rules

Start a path with the namespace that owns the name. Each dot selects a member. Leave off the file extension.

| Namespace | What it contains | Example |
| --- | --- | --- |
| `folder` | The current [logical folder](#parenthesized-folders), including subfolders as namespaces | `folder.bar` |
| `root` | The root of the current source tree | `root.reports.format` |
| `library` | The package's `library/` from its application or scripts | `library.reports.format` |
| `deps` | The [dependencies](/architecture/dependencies) declared for the current package, by key | `deps.farm.cows` |
| `std` | The standard library provided by the compiler | `std.time.now` |

In a package, `root` starts at `library/`, `application/` or `scripts/`, whichever contains the file. It never starts at the directory containing `package.fa`. Use `root` to reach a parent or another branch of the same tree. A library cannot access the application. Tests use the same paths as the files they test.

For a [standalone program](/architecture/overview#standalone-files), the entry file's directory is the root for the whole program. At the root, `folder` and `root` name the same namespace. Moving a file to another logical folder changes what `folder` means. Moving it within the same root keeps `root` fixed.

[Configuration files](/architecture/configuration#sharing-values-between-configuration-files) have their own restricted set of helpers. A package configuration can use `folder` for adjacent helpers and `workspace` to reach workspace helpers.

### Shortening paths with destructuring

With [destructuring](/operations/destructuring#imports), a single `use` can name several exports, as in `use { bar, format } = folder`. You can rename an export with `as`. In `summary.fa`, these aliases select the same two functions as above.

```fa
use { format as shortFormat } = folder
use { format as longFormat } = root

export function = (amount: Integer): String => {
	let short = shortFormat(amount)
	let long = longFormat(amount)
	"{short} ({long})"
}
```

You can also alias a single export (`use shortFormat = folder.format`) or a namespace (`use reports = root.reports`, then `reports.format`). A `use` can appear at the top level or inside a block. It introduces only the names you write.

An alias of a module or namespace member keeps the original declaration's identity and access rights. It never copies or initializes a second value. Unlike a [reference](/values/declaring-values) into a value such as `use first = people[0]`, a module alias is never invalidated.

## Name lookup

For a bare name such as `format`, Fa searches in this order.

1. The scopes inside the file, from innermost to outermost. These include parameters, declarations, `use` aliases and [the file's own name](#the-files-own-name) when it exports a value, type, function, predicate or namespace.
2. The [prelude](#prelude), including the predefined namespaces available in this context.

If neither defines the name, compilation fails. A file named `format.fa` beside the caller does not make `format` a local name. To call it, write `folder.format(amount)` or declare an alias. The same rules apply to names in types, signatures, initializers and function bodies.

```fa
-- reports/summary.fa, with two format.fa files as above
function format = (n: Integer) => "local {n}"

export function = (n: Integer): String => {
	let local = format(n)
	let nearby = folder.format(n)
	let shared = root.format(n)
	"{local}, {nearby}, {shared}"
}
```

A qualified path looks up each member only in the selected namespace. A dependency key can match a root entry because `deps.farm` and `root.farm` are distinct. A private function can share a name with a neighboring file. If you declare `use format = folder.format` in the same scope as `function format`, the two local declarations conflict.

The names `folder`, `root`, `library`, `deps` and `std` are reserved for namespace access. They cannot be shadowed by a local binding, a parameter, an alias or the file's own export name. They are not keywords. A field such as `tree.root` is still valid. [Ordinary shadowing](/values/declaring-values#shadowing) applies to other names, including aliases in an enclosing block. Shadowing another name of the prelude produces a warning.

Standalone programs and scripts follow explicit references from one file to the next. Selecting `folder.tools.format` leaves unrelated programs in `tools/` out of the compilation.

The compiler rejects duplicate names in one scope or namespace, even if neither entry is used.

- `report.fa` and `report/` cannot sit side by side.
- `report.fa` and `(group)/report.fa` both introduce `report` in the same folder.
- A module-level declaration cannot have the same name as the file's own export.

File and folder names follow these rules:

- The name of a `.fa` file without its extension, and the name of a folder that contains `.fa` files, must be a valid [identifier](/getting-started/syntax-basics#identifiers). `my-file.fa` or `2d.fa` is a compile error.
- `*.test.fa` files are never names: they can't be used from other files.
- A [worker file](/advanced/concurrency#2-workers) `MathWorker.worker.fa` is named by the part before `.worker.fa`: `MathWorker`. So is a [foreign file](/advanced/foreign-code#foreign-files): `Database.foreign.fa` is `Database`.
- The [files of a renderer](/advanced/components#the-files-of-a-renderer), like `Text.html.fa`, `Text.dom.js` or `render.js`, are never names. A folder that contains one has a name, as with a `.fa` file.
- Two entries of the same folder whose names differ only by case (`User.fa` and `user.fa`) are a compile error, so a project behaves the same on every file system.
- The other files that don't end in `.fa`, and the folders that contain nothing else, are ignored: they can be read at compile time (`@readFile`), and their names don't have to be identifiers. Names that start with a `.` are ignored.

The right-hand side of a `use` never sees the name being declared. To [re-export](#re-exporting) a neighbor under its own name, write `use User = folder.User`.

## Exporting code

Each module in `library/` or `application/` must export exactly one entity. Its name comes from the file. Test files have no export.

### Exporting a value

```fa
export = 42
```

A neighbor can read the export of `answer.fa` directly.

```fa
console.log(folder.answer) -- 42
```

An export can have a type annotation, like any declaration:

```fa
export: Integer = 42
```

An exported value is deeply immutable, like a value declared with `let`.

### Exporting a mutable value

`export mutable` exports a value that other files can modify. For example, put this counter in `visits.fa`.

```fa
export mutable: Integer = 0
```

```fa
-- main.fa
use visits = folder.visits
let before = visits
visits += 1
console.log(before, visits) -- 0 1
```

A read of `visits` sees the latest value. The earlier `let` keeps the value it read. The [module-level value](/values/declaring-values#module-level-values) lives as long as the program.

The following example uses pools, planned for level 7.

```fa planned
-- people.fa
use Person = folder.Person
export mutable: Pool<Person> = []
```

```fa planned
use people = folder.people

function addAna = () mutates people => {
	use ana = people.add({ name = "Ana" })
	ana.name = "Anna"

	people = [] -- this works too: the value is replaced for every file
}
```

Each file sees the same storage, whether a write changes a field or replaces the whole value. Pool elements can be linked with [relations](/advanced/relations). A function that changes a value declares the affected path, such as `mutates people.size` for `people.add`.

### Exporting a function

```fa
export function = (x: Integer, y: Integer) => x + y
```

`export async function` declares an [asynchronous function](/advanced/concurrency).

```fa planned
use { HttpError } = std.http

export async function = (url: String): String throws HttpError => {
	let response = try await std.http.get(url)
	response.text()
}
```

### Exporting a type

```fa
export type = {
	name: String
	age: Integer
	isActive: Boolean
}
```

It can then be used in type annotations:

```fa
use User = folder.User

function describe = (user: User): String => "{user.name}, {user.age} years old"

function createUser = (name: String, age: Integer) => User {
	name
	age
	isActive = true
}

console.log(describe(createUser("Ada", 37))) -- Ada, 37 years old
```

### Exporting a generic

The generic parameters of an exported type or function come right after `type` or `function`, where the name would be:

```fa
-- in "Pair.fa"
export type<First, Second> = { first: First, second: Second }
```

```fa
-- in "first.fa"
export function = <Item>(items: Array<Item>): Item? => items.get(0)
```

A neighbor can use `folder.Pair<String, Integer>` and `folder.first([1, 2, 3])`. See [generics](/types/generics).

### Exporting a namespace

To export several related values, export a namespace:

```fa
export namespace = {
	let defaultValue = 100

	function increment = (x: Integer) => x + 1

	function decrement = (x: Integer) => x - 1

	namespace constants = {
		let pi = 3.14159
		let maximumUsers = 1000
	}
}
```

Give the namespace exported by `numbers.fa` a local name.

```fa
use numbers = folder.numbers
console.log(numbers.defaultValue) -- 100
console.log(numbers.increment(5)) -- 6
console.log(numbers.constants.pi) -- 3.14159
```

Any file can read a `mutable` member of an exported namespace. Only the declaring file can write it. This also applies to an alias of the member and to operations that change a collection.

```fa
-- counter.fa
export namespace = {
	mutable count = 0
	function read = () => count
}
```

```fa
-- main.fa
use counter = folder.counter
console.log(counter.read()) -- 0
counter.count = 10 -- error EFF013, only counter.fa can assign this member
```

A standalone file or a test can update its own namespace members directly. The next read observes the new value.

```fa
namespace counter = {
	mutable count = 0
	function read = () => count
}

counter.count += 1
console.log(counter.read()) -- 1
```

A namespace can expose a function that changes a member. Its signature declares the [mutation effect](/functions/defining-functions#mutating-parameters).

```fa
-- counter.fa
export namespace = {
	mutable count = 0

	function increment = () mutates count => {
		count += 1
	}
}
```

To let every file write a value directly, export it on its own with `export mutable`.

### Private members

A member whose name starts with `#` is private: it can be used inside the namespace, but it is not exported.

```fa
-- prices.fa
export namespace = {
	function total = (units: Integer) => units * #price()
	function #price = () => 4
}
```

```fa
-- main.fa
use prices = folder.prices
console.log(prices.total(3)) -- 12
prices.#price() -- error MOD009, the helper is private
```

The module-level declarations of a file that are not exported are private to the file.

Use `#` on members of a namespace or type. A private namespace member can be named directly or through its namespace from within that namespace, including its nested scopes. Give a private field an ordinary local name when destructuring it inside a method, as in `let { #key as key } = self`.

### The file's own name

Inside a file, the file name designates its export. A function can use this name to call itself.

```fa
-- countdown.fa
export function = (n: Integer): String => {
	if n <= 0 { return "go" }
	"{n} {countdown(n - 1)}"
}
```

The same rule applies to an anonymous `export mutable` value and a type that refers to itself. These examples also use pools, planned for level 7.

```fa planned
-- in "people.fa"
use Person = folder.Person
export mutable: Pool<Person> = []

function clearPeople = () mutates people => {
	people.clear() -- `people` is the export of this file
}
```

```fa planned
-- in "Person.fa"
use people = folder.people
export type = {
	name: String
	bestFriend: (Person in people)? -- `Person` is the export of this file
	bestFriendOf: Pool<people->bestFriend>
}
```

A module-level declaration with the same name as the file is a compile error.

### Export forms

These are all the forms of `export`:

| Form | Exports |
| --- | --- |
| `export = value`, `export: Type = value` | a deeply immutable value |
| `export mutable = value`, `export mutable: Type = value` | a value that every file can modify |
| `export function = ...`, `export function = <Item>(...) => ...` | a function, generic or not |
| `export predicate = (x: Integer) => x > 0` | a [predicate](/functions/contracts#predicates), possibly generic |
| `export async function = ...` | an asynchronous function |
| `export type = ...`, `export type<First, Second> = ...` | a type, generic or not |
| `export namespace = { ... }` | a namespace |

`state`, `derived` and `static` values can't be exported in this version. Declare a `static` value as a member of an exported namespace; a `state` or `derived` value can't be declared in any namespace, exported or not: declare it at the top of the file, and export a function that reads it.

## Module-level values and initialization

A module-level value is a value declared at the top of a file, or as a member of a namespace, exported or not. It lives as long as the program (see [module-level values](/values/declaring-values#module-level-values)).

Files in `library/` and `application/` contain declarations. The compiler accepts `let`, `mutable`, `state`, `derived`, `watch`, namespace aliases and references with `use`, `function`, `predicate`, `type`, `namespace` and `export`. Top-level calls and assignments belong in [standalone files](/architecture/overview#standalone-files) and [scripts](/architecture/packages#what-each-part-is-for).

A `watch` block at the top of a file lives as long as a module-level value. It starts with the first of these values that it reads.

Later levels add `static`, `@if` around declarations and `@for` around declarations without a name. The last group includes `watch` blocks and tests in test files.

Module-level values are initialized once, before the program starts:

- The compiler uses the same initialization order for constants and computed values. A later compiler can emit constant data directly for initializers it can evaluate at compile time.
- The other values are initialized in **dependency order**: a value is initialized after every module-level value its initializer reads, directly or through the functions it calls. Values that don't depend on each other are initialized in declaration order within a file, and files in the alphabetical order of their paths.
- Only the values the program uses are initialized: the ones reachable from the entry function, from the top-level statements of a standalone file or a script, or from the tests being run.
- In a standalone file or a script, a value at the top level starts at its own line, between the statements around it. If a line above it needs the value, directly or through a function, the value is initialized before the first statement instead. The values of a namespace always are.
- A cycle between initializers is a compile error (`MOD007`). Functions can call one another recursively. A [recursive type](/advanced/memory-management#recursive-types) must have a finite construction.

```fa
-- in "a.fa"
export = folder.b + 1
```

```fa
-- in "b.fa"
export = folder.a + 1 -- error MOD007, the initializers form a cycle
```

An initializer can't propagate an error with `try`, since there is no function to propagate it to: handle it with `catch`. An initializer can't use `await`.

On normal program exit, the program destroys the remaining module values in reverse initialization order.

With the planned worker support, a `.worker.fa` file runs on the worker's thread. it can't use a module-level `mutable` value, unless the value's type is thread-safe (a `Mutex`, an atomic or a `Channel`, see [concurrency](/advanced/concurrency)).

## Advanced features

### Parenthesized folders

Folders with parentheses `(utils)` group files without creating a namespace:

```
library/
  └── (utils)/
      ├── format.fa
      └── validate.fa
```

A file at the root of `library/` reaches these helpers as `folder.format` and `folder.validate`. A file anywhere in the library can use `root.format` and `root.validate`.

A parenthesized folder merges into its parent at any depth. In the [earlier example](#importing-code), `reports/summary.fa` uses `folder.bar` for `reports/(charts)/bar.fa`. Inside `bar.fa`, `folder.format` selects `reports/format.fa`. From anywhere in the library, `root.reports.bar` selects the same export.

### Re-exporting

An exported namespace can give a public name to an alias. The paths in this example start in the folder containing `index.fa`.

```fa
-- index.fa
export namespace = {
	use User = folder.User
	use createUser = folder.createUser
	let version = "1.0.0"
}
```

## Prelude

Every file sees the **prelude**, the names the compiler provides. It comes last in [name lookup](#name-lookup).

This table describes the full language. Pools, columnars and foreign types arrive at level 7. Of the `std` APIs below, `std.time.sleep`, `std.ui`, `std.html`, `std.plainText` and the static namespaces are available.

| Kind | Names |
| --- | --- |
| Types | `Boolean`, `String`, `Bytes`, `Integer`, `Float`, `BigInt`, `Percentage`, `Byte`, `Int8` to `Int128`, `UInt8` to `UInt128`, `Float32`, `Float64`, `None`, `Never`, `Void`, `Array`, `Set`, `Map`, `Pool`, `Columnar`, the `Growing` collections, `Tuple`, `Range`, `Task`, `Optional`, `Error`, `Schema` with its [parts](/types/types-at-runtime#the-schema-type), `DirectoryEntry`, `Subscription` |
| Type constructors and functions | `Enum`, `Union`, `Errors`, `Fields`, `CStruct`, `CArray`, `Pick`, `Omit`, `Type` and the other [type functions](/types/type-functions) |
| Values | `console` (`console.log`, and `console.error` for the error output), `Math`, `Task` (with `Task.all`, `Task.any` and `Task.settled`) |
| Errors | `IndexError`, `CapacityError`, `KeyNotFound`, `DivisionByZero`, `ArithmeticError`, `ParseError`, `Utf8Error`, `Cancelled` |
| Module paths | `folder` and `root` in source trees, `deps` in packages, `library` in applications and scripts with a library. See [import rules](#import-rules). |
| Standard library | `std`, including the [static namespaces](/architecture/configuration#configuration-at-compile-time) `std.package`, `std.build`, `std.develop` and `std.test` |
| Standalone files and scripts | `arguments`, the command-line arguments |

`std` is a namespace provided by the compiler, which holds the standard library: `std.concurrency` (`Mutex`, `AtomicInteger`, `AtomicBoolean`, `Ordering`, `Channel`, `ChannelClosed`, `WorkerPool`, `WorkerTimeout`), `std.fs` (`File`, `FileError`), `std.json` (`Json`, `JsonError`), `std.http`, `std.time` (`now`, `sleep`), `std.c` (the C types, see [foreign code](/advanced/foreign-code#c-types)), `std.ui` (the [base components](/advanced/components#the-base-components)), `std.html` and `std.plainText` (which [render a component](/advanced/components#rendering-to-a-value) to a `String`), and so on. In [foreign files](/advanced/foreign-code), the prelude also contains `Pointer` and `CString`. It is used like any namespace:

```fa planned
use { Channel, Mutex } = std.concurrency
```

Some parts of `std` exist only on some targets: using one on a target that lacks it is a compile error.

`std.fs` is unavailable on `web`, and `std.net` on `web` and `wasm`. Without a C library, `native-freestanding` has no `std.fs`, `std.net` or `std.json`; its `std.build.target` value remains `"native"`.

## Building a library

A library exposes the exports of its modules under `library/`. Test files are excluded.

Let's say you're building a library called `farm` that exports utilities to manage a farm:

```
farm/
  ├── package.fa  <-- your configuration file
  ├── dependencies.fa  <-- your dependencies
  └── library/
      ├── (animals)/  <-- because of the parentheses, this folder is not a namespace
      │   ├── cows.fa
      │   ├── cows.test.fa  <-- test files are colocated with the source files
      │   └── pigs.fa
      └── machines/
          ├── tractor.fa
          ├── tractor.test.fa
          ├── harvester.fa
          └── irrigator.fa
```

A package that declares the dependency as `farm` reaches its five exports through `deps.farm`. Suppose each file exports a string.

```fa
console.log(
	deps.farm.cows
	deps.farm.pigs
	deps.farm.machines.tractor
	deps.farm.machines.harvester
	deps.farm.machines.irrigator
)
```

The caller can also give all five exports local names with one `use`.

```fa
use {
	cows
	pigs
	machines { tractor, harvester, irrigator }
} = deps.farm
```

:::tip
The library's `root.machines.tractor` and its consumer's `deps.farm.machines.tractor` reach the same export. Use `#` members to keep implementation details private.
:::

Libraries are shared as source. The compiler reads them from [sibling packages](/architecture/workspaces#depending-on-a-sibling-package). The [library deployment guide](/guides/deploy-a-library) describes publication through Git.

## Importing a library

To use a library, declare it in the `dependencies.fa` file at the root of your package (or of your workspace, to share it between all packages):

```fa
-- dependencies.fa
export = {
	farm = "../farm"
}
```

Use `deps.farm.cows` or `deps.farm.machines.tractor` in the package's library, application, scripts or tests.

Remote sources and inline imports are planned. See [dependencies](/architecture/dependencies).

## Compiling an application

The same way your library files live in the `library/` directory, your application files live in the `application/` directory.

```
my-app/
  ├── package.fa
  ├── library/
  │   └── math.fa
  └── application/
      └── main.fa
```

In your `package.fa`, you can specify the targets you want to compile for (`web`, `bun`, `node`, `native`, `wasm`). See [configuration](/architecture/configuration#targets).

### The entry point

`application/main.fa` is the entry point of the application (another file can be chosen with the `entry` field of the [configuration](/architecture/configuration#entry)). It exports a function, which is called when the program starts, after the module-level values are initialized:

```fa
-- application/main.fa
export function = () => {
	console.log("Hello, World!")
}
```

The entry function may take the command-line arguments as `arguments: Array<String>`, and may return an exit code as an `Integer`. The errors it can fail with are declared with `throws`, like for any other function:

```fa
-- application/main.fa
export function = (arguments: Array<String>): Integer => {
	let name = arguments.get(0) ?? "World"
	console.log("Hello, {name}!")
	0
}
```

`arguments` holds the arguments that follow the program name, without the program name itself: `arguments.get(0)` is the first one. A standalone file or a script sees the same array as an implicit `arguments` at its top level. On the `web` target, `arguments` is empty and the exit code is ignored.

The compiler infers the `mutates` and `invalidates` effects of the entry function, standalone statements and tests.

An `async` entry function can use `await`.

```fa planned
-- application/main.fa
use { HttpError } = std.http

export async function = (): Integer throws HttpError => {
	let page = try await std.http.get("https://example.com")
	console.log(page.text())
	0
}
```

An application with a user interface exports a component instead of a function. The [renderer of the target](/advanced/components#starting-an-application) displays it:

```fa
-- application/main.fa
use { Text } = std.ui

export component = {
	render {
		Text { value = "Hello, World!" }
	}
}
```

The exit code of the program is:

- the `Integer` returned by the entry function, or `0` if it returns nothing;
- `1` if an error escapes the entry function: the error is reported on the error output;
- `101` if the program [stops](/values/errors) on a failed runtime check, like an integer overflow.

### Development

Run `fa run` inside the package to compile and run the application, on Bun by default. The planned `fa develop` command will also watch for changes and rerun tests.

```bash
fa develop
```

See [hot reloading](/architecture/hot-reloading) for the planned development workflow.

### Compilation

Use `fa build` to compile the application. By default it writes `build/bun/main.js`. With `--target=native` it writes an executable that has the name of the package, such as `build/native/scores`.

```bash
fa build
fa build --target=native
```

## Workspaces

To work on several packages at once, group them in a [workspace](/architecture/workspaces).

:::implementation
## Implementation details

### Name resolution

A bare identifier resolves in lexical scopes, then in the prelude. The [shadowing case](../../conformance/modules/level-2/shadowing/) and [explicit paths case](../../conformance/modules/level-2/explicit-paths/) exercise local names alongside `folder` and `root`. The [CLI tests](../../packages/cli/tests/command/module_paths.rs) add and remove a neighbor while checking that a root path keeps its target.

A [bare name matching a neighbor](../../conformance/modules/level-2/bare-neighbor/) gets a suggestion with the qualified path and an alias. Looking up the suggestion reads only name tables. A [missing qualified member](../../conformance/modules/level-2/missing-folder-member/) fails in the selected namespace.

The [codebase parser](../../packages/codebase-parser/src/) builds folder tables, merges `(group)` folders and records invalid names and collisions. The [checker](../../design/checker.md#71-files-and-startup) resolves lexical names, aliases, module paths and the prelude. It checks access at namespace and type boundaries. A [re-export](../../conformance/modules/level-2/reexport/) keeps the original declaration's identity.

The [driver](../../packages/driver/src/project.rs) supplies dependency paths in stable order. When lookup requests a library file, the driver parses it and checks the expanded source set. When a file appears or disappears, the [next build](../../design/incremental-compilation.md#processing-a-revision) resolves every name again.

### Entry points and initialization

The [entry role](../../packages/checker/src/entry.rs) distinguishes applications, standalone programs, modules and configuration files. The [startup check](../../packages/checker/src/startup.rs) follows the reads of each initializer, including calls and defaults. It reports cycles and retains the values needed by each entry or test. The IR records the order and which bindings are shared. Both engines observe [writes to the same exported value](../../conformance/modules/level-2/global-mutable/).

The checker carries the resolved declaration through imports and aliases. The [owner example](../../conformance/modules/level-3/owner/) follows a reference result through a re-export. The [cleanup example](../../conformance/modules/level-3/cleanup/) replaces an exported resource and checks reverse destruction order. The [interface tests](../../packages/driver/tests/ownership.rs) change an exported effect or returned owner path and check the diagnostic in the unchanged caller after each build.

### Native

- A module-level value has a [stable address](../../design/native-code.md#entries-and-module-values). The entry initializes the values in the order of the [startup check](../../packages/checker/src/startup.rs) and destroys them in reverse order on a normal exit.
- Module-level `use` and `mutable use` references initialize after their owners. Each refers to the original data. The same ordering applies to JavaScript.
- `export mutable` is replaced in place: an assignment destroys the old value and writes the new one at the same address.
- Each source file is a [unit](../../design/native-code.md#8-units), generated from its own functions and the signatures of the others.

The planned `Json.parse` implementation checks a parsed tree against the expected schema before constructing the value, with the same diagnostics as JavaScript. Native integers accept all `Int64` values. JavaScript JSON integers stop at ±(2^53 − 1). On `wasm`, the JavaScript loader supplies file and clock operations, using `node:fs` for files on Node.js.

### JavaScript

- The compiler generates a single JavaScript module for the entry and the modules it uses. Reads and writes share the program's module-level storage.
- The planned separate-module design gives each source file a JavaScript module and uses an explicit initialization function for the program.
- In that design, an `export mutable` value is exported as an ES module live binding (`export let x`) with a generated accessor (`export const x$ref = { get v() { … }, set v(value) { … } }`). Other files read the binding directly and write through the accessor (`x$ref.v = …`).
:::
