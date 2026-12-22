# Modules

Fa organizes code by the file system rather than by import statements. This page explains how code is imported and exported.

## Core principles

1. Each module has a **single export**, which can be a value, function, predicate, type or namespace. Standalone programs and scripts can omit the export. [Test files](/architecture/testing) export nothing.
2. **Implicit namespaces**: each folder is a namespace.
3. **Implicit imports**: no import statement is needed for sibling files or root files.
4. **Grouping without namespacing**: a folder written `(myFolderName)` groups files without creating a namespace.

:::note
Level 2 supports neighboring modules, package roots and [workspace dependencies](/architecture/dependencies#sibling-packages). Standalone programs and scripts follow references from one file to the next. If a local function named `read` hides a neighboring `read.fa`, calling that function leaves the neighboring program out of the compilation. Accessing `tools.format` selects that module in the `tools` folder. Other files in that folder can remain independent programs. `use` can alias a namespace or its members. References to places inside a value, asynchronous entries, compile-time code and reactive declarations are planned for later levels.
:::

## Importing code

In Fa, importing code is much simpler than in languages like JavaScript: code becomes available based on where it lives in the file structure.

### Example file structure

Each package has two roots: `library/` and `application/` (see [packages](/architecture/packages)). In this example, we are in the `library/` root:

```
library/
  ├── myRootFile.fa
  └── myFolder/
      ├── myFile.fa        <-- we are here
      ├── myOtherFile.fa
      └── mySubFolder/
          └── mySubFile.fa
```

#### Comparison with JavaScript

In JavaScript, explicit imports are required:

```js
import myOtherFile from "./myOtherFile.js"
import mySubFile from "./mySubFolder/mySubFile.js"
import myRootFile from "../myRootFile.js"

console.log(myOtherFile, mySubFile, myRootFile)
```

In Fa, you write nothing: you use the namespaces available to the file.

```fa
console.log(
	myOtherFile -- sibling file: available directly
	mySubFolder.mySubFile -- through the sibling folder's namespace
	myRootFile -- root file: available everywhere in the same root
)
```

Organize the root of your `library/` and `application/` directories into folders, so the global namespace stays small.

### Import rules

- **Sibling files**: available directly, by filename without the extension.
- **Sibling folders**: available directly, as namespaces.
- **Nested files**: available through the folder namespaces (`folder.file`).
- **Root entries**: the files and folders at the root of `library/` or `application/` are available from anywhere in the same root.
- **Library files from the application**: available through the `library` namespace (`library.myFolder.myFile`).
- **Dependencies**: available from anywhere in the package, by the name given in `dependencies.fa` (see [dependencies](/architecture/dependencies)).
- **The prelude**: the built-in types and values, available everywhere (see [the prelude](#prelude)).
- **Parent directory files**: not directly accessible; reach them from the root.

:::tip
**Editor support**: ideally, the editor highlights implicitly available names with a distinct color, to tell them apart from locally declared ones.
:::

### Shortening paths with destructuring

Since files and folders are available through namespaces, you never need to import them. But you can create aliases of nested values by [destructuring](/operations/destructuring) them with `use`, to avoid repeating long paths:

```fa
-- Give three members of utils.text local names.
use { formatDate, validateEmail as isEmail, slugify } = utils.text

function welcome = (email: String, today: String): String => {
	if isEmail(email) {
		return "Welcome, {slugify(email)}! Today is {formatDate(today)}."
	}
	utils.dialogs.alert("Invalid email")
	""
}
```

A single value can also be aliased on its own:

```fa
use Component = react.Component
```

`use` never copies anything: it only gives a new name to an existing value. An alias of a file, of a member of a namespace or of a dependency is never invalidated, unlike a [reference](/values/declaring-values) to a place inside a value, such as `use first = people[0]`.

## Name lookup

A name is looked up in this order, and the first match wins:

1. the **local scopes**, from the innermost to the outermost: blocks, the function, then the module-level declarations of the file and the [file's own name](#the-files-own-name);
2. the **siblings** of the file: the files and folders of its folder, including the contents of its `(group)` folders;
3. the **root entries**: the files and folders at the root of `library/` or `application/` (with the contents of their `(group)` folders), and the `library` namespace in `application/`;
4. the **dependencies** of the package;
5. the **prelude**.

```
library/
  ├── format.fa
  └── reports/
      ├── format.fa
      └── summary.fa      <-- `format` is `reports/format.fa`, a sibling
```

Shadowing a name of a later level is allowed: a sibling `format.fa` shadows a root `format.fa`, and a local declaration shadows both. Shadowing a name of the prelude is a warning.

Two entries with the same name at the same level are a compile error, wherever the name is used:

- a file `report.fa` and a folder `report/`;
- a file and a file of a `(group)` folder in the same folder;
- a dependency key and a root entry, or a root entry named `library` in `application/`;
- a module-level declaration of a file and the file's own name.

File and folder names follow these rules:

- The name of a `.fa` file without its extension, and the name of a folder that contains `.fa` files, must be a valid [identifier](/getting-started/syntax-basics#identifiers). `my-file.fa` or `2d.fa` is a compile error.
- `*.test.fa` files are never names: they can't be used from other files.
- A [worker file](/advanced/concurrency#2-workers) `MathWorker.worker.fa` is named by the part before `.worker.fa`: `MathWorker`. So is a [foreign file](/advanced/foreign-code#foreign-files): `Database.foreign.fa` is `Database`.
- Two entries of the same folder whose names differ only by case (`User.fa` and `user.fa`) are a compile error, so a project behaves the same on every file system.
- Files that don't end in `.fa`, and folders that contain no `.fa` file, are ignored: they can be read at compile time (`@readFile`), and their names don't have to be identifiers. Names that start with a `.` are ignored.

The right-hand side of a declaration never sees the name being declared: in `use User = User`, the right-hand `User` is looked up as if the left-hand one didn't exist (see [re-exporting](#re-exporting)).

## Exporting code

Every file in Fa exports exactly one entity. The exported entity is automatically named after the file itself.

A file of `library/` or `application/` without an export is an error. Only a standalone file and the scripts, which are programs rather than modules, can have none.

### Exporting a value

```fa
export = 42
```

The value is available through the filename:

```fa
-- if the code above is in "answer.fa"
console.log(answer) -- 42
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
let before = visits
visits += 1
console.log(before, visits) -- 0 1
```

A read of `visits` sees the latest value. The earlier `let` keeps the value it read. The [module-level value](/values/declaring-values#module-level-values) lives as long as the program.

The following example also needs mutation effects, references and pools, planned for later levels.

```fa planned
export mutable: Pool<Person> = []
```

```fa planned
-- if the value above is in "people.fa"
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

Level 5 adds `export async function` for asynchronous functions.

```fa planned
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
-- User.fa exports the type above.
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

They are used like any generic: `Pair<String, Integer>`, `first([1, 2, 3])`. See [generics](/types/generics).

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

Its members are accessible through the filename:

```fa
-- if the namespace above is in "numbers.fa"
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
console.log(counter.read()) -- 0
counter.count = 10 -- error EFF013, only counter.fa can assign this member
```

At level 2, a standalone file or a test can update its own namespace members directly. The next read observes the new value.

```fa
namespace counter = {
	mutable count = 0
	function read = () => count
}

counter.count += 1
console.log(counter.read()) -- 1
```

Level 3 adds mutation effects. A namespace will be able to expose a function that changes a member and declares the change in its signature.

```fa planned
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

The same rule applies to an anonymous `export mutable` value and a type that refers to itself. These examples also use references, mutation effects and pools, planned for later levels.

```fa planned
-- in "people.fa"
export mutable: Pool<Person> = []

function clearPeople = () mutates people => {
	people.clear() -- `people` is the export of this file
}
```

```fa planned
-- in "Person.fa"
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
| `export async function = ...` | an asynchronous function (level 5) |
| `export type = ...`, `export type<First, Second> = ...` | a type, generic or not |
| `export namespace = { ... }` | a namespace |

`state`, `derived` and `static` values can't be exported in this version. Declare a `static` value as a member of an exported namespace; a `state` or `derived` value can't be declared in any namespace, exported or not: declare it at the top of the file, and export a function that reads it.

## Module-level values and initialization

A module-level value is a value declared at the top of a file, or as a member of a namespace, exported or not. It lives as long as the program (see [module-level values](/values/declaring-values#module-level-values)).

Files in `library/` and `application/` contain declarations. Level 2 accepts `let`, `mutable`, namespace aliases with `use`, `function`, `predicate`, `type`, `namespace` and `export`. Top-level calls and assignments belong in [standalone files](/architecture/overview#standalone-files) and [scripts](/architecture/packages#what-each-part-is-for).

Later levels add `state`, `derived`, `watch`, `static`, `@if` around declarations and `@for` around declarations without a name. The last group includes `watch` blocks and tests in test files. A top-level `watch` lives as long as a module-level value.

Module-level values are initialized before the program starts, once:

- Level 2 uses the same initialization order for constants and computed values. A later compiler can emit constant data directly for initializers it can evaluate at compile time.
- The other values are initialized in **dependency order**: a value is initialized after every module-level value its initializer reads, directly or through the functions it calls. Values that don't depend on each other are initialized in declaration order within a file, and files in the alphabetical order of their paths.
- Only the values the program uses are initialized: the ones reachable from the entry function, from the top-level statements of a standalone file or a script, or from the tests being run.
- A cycle between initializers is a compile error (`MOD007`). Functions can call one another recursively. Recursive data types depend on the reference rules of level 3.

```fa
-- in "a.fa"
export = b + 1
```

```fa
-- in "b.fa"
export = a + 1 -- error: the initializers of `a` and `b` depend on each other
```

An initializer can't propagate an error with `try`, since there is no function to propagate it to: handle it with `catch`. An initializer can't use `await`.

Level 3 adds destruction in reverse initialization order on normal program exit.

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

Files in parenthesized folders are accessed directly:

```fa
-- no need to write utils.format
console.log(format("Hello"))
console.log(validate("email@example.com"))
```

A parenthesized folder can be at any level, and can contain other folders: its contents merge into its parent folder, as if they were written there. In `reports/(charts)/bar.fa`, `bar` is a sibling of the files of `reports/`, and other files reach it as `reports.bar`. A parenthesized folder at the root of `library/` adds root entries.

### Re-exporting

To create an aggregated export, re-export values from other files:

```fa
-- index.fa
export namespace = {
	-- Each right side still refers to a sibling file.
	use User = User
	use createUser = createUser
	let version = "1.0.0"
}
```

## Prelude

Every file sees the **prelude**, the names the compiler provides. It comes last in [name lookup](#name-lookup).

This table describes the full language. Tasks and cancellation arrive at level 5, subscriptions at level 6 and pools, columnars, foreign types and static configuration at level 7. The `std` APIs below are planned.

| Kind | Names |
| --- | --- |
| Types | `Boolean`, `String`, `Bytes`, `Integer`, `Float`, `BigInt`, `Percentage`, `Byte`, `Int8` to `Int128`, `UInt8` to `UInt128`, `Float32`, `Float64`, `None`, `Never`, `Void`, `Array`, `Set`, `Map`, `Pool`, `Columnar`, the `Growing` collections, `Tuple`, `Range`, `Task`, `Optional`, `Error`, `Schema`, `Subscription` |
| Type constructors and functions | `Enum`, `Union`, `Errors`, `Fields`, `CStruct`, `CArray`, `Pick`, `Omit`, `Type` and the other [type functions](/types/type-functions) |
| Values | `console` (`console.log`, and `console.error` for the error output), `Math`, `Task` (with `Task.all`, `Task.any` and `Task.settled`) |
| Errors | `IndexError`, `CapacityError`, `KeyNotFound`, `DivisionByZero`, `ArithmeticError`, `ParseError`, `Utf8Error`, `Cancelled` |
| Standard library | `std`, including the [static namespaces](/architecture/configuration#configuration-at-compile-time) `std.package`, `std.build`, `std.develop` and `std.test` |
| Standalone files and scripts | `arguments`, the command-line arguments |

`std` is a namespace provided by the compiler, which holds the standard library: `std.concurrency` (`Mutex`, `AtomicInteger`, `AtomicBoolean`, `Ordering`, `Channel`, `ChannelClosed`, `WorkerPool`, `WorkerTimeout`), `std.fs` (`File`, `FileError`), `std.json` (`Json`, `JsonError`), `std.http`, `std.time` (`now`, `sleep`), `std.c` (the C types, see [foreign code](/advanced/foreign-code#c-types)), and so on. In [foreign files](/advanced/foreign-code), the prelude also contains `Pointer` and `CString`. It is used like any namespace:

```fa planned
use { Channel, Mutex } = std.concurrency
```

Some parts of `std` exist only on some targets: using one on a target that lacks it is a compile error.

`std.fs` is unavailable on `web`, and `std.net` on `web` and `wasm`. Without a C library, `native-freestanding` has no `std.fs`, `std.net` or `std.json`; its `std.build.target` value remains `"native"`.

## Building a library

When building a library, all files and folders of the `library/` directory are available to the outside world.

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

The library offers five exports under the `farm` namespace. Suppose each file exports a string. A caller can use their full paths.

```fa
console.log(
	farm.cows
	farm.pigs
	farm.machines.tractor
	farm.machines.harvester
	farm.machines.irrigator
)
```

The caller can also give all five exports local names with one `use`.

```fa
use {
	cows
	pigs
	machines { tractor, harvester, irrigator }
} = farm
```

:::tip
These are the exact same namespaces that the library's own files see: there is no separate public API to declare. Use `#` members to keep implementation details private.
:::

Libraries are shared as source. Level 2 reads them from [sibling packages](/architecture/workspaces#depending-on-a-sibling-package). The [library deployment guide](/guides/deploy-a-library) describes publication through Git.

## Importing a library

To use a library, declare it in the `dependencies.fa` file at the root of your package (or of your workspace, to share it between all packages):

```fa
-- dependencies.fa
export = {
	farm = "../farm"
}
```

The library is then available as a namespace in every file of the package: `farm.cows`, `farm.machines.tractor`...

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

At level 3, the compiler infers the `mutates` and `invalidates` effects of the entry function, standalone statements and tests.

Level 5 will allow the entry function to use `await`.

```fa planned
-- application/main.fa
export async function = (): Integer throws HttpError => {
	let page = try await std.http.get("https://example.com")
	console.log(page.text())
	0
}
```

The exit code of the program is:

- the `Integer` returned by the entry function, or `0` if it returns nothing;
- `1` if an error escapes the entry function: the error is reported on the error output;
- `101` if the program [stops](/values/errors) on a failed runtime check, like an integer overflow.

### Development

Run `fa run` inside the package to compile and run the application on Bun. The planned `fa develop` command will also watch for changes and rerun tests.

```bash
fa develop
```

See [hot reloading](/architecture/hot-reloading) for the planned development workflow.

### Compilation

Use `fa build` to compile the application. The current CLI supports `--target=bun` and writes `build/bun/main.js` by default.

```bash
fa build
fa build --target=bun
```

## Workspaces

To work on several packages at once, group them in a [workspace](/architecture/workspaces).

:::implementation
## Implementation details

### Name resolution

The [codebase parser](../../packages/codebase-parser/src/) builds folder tables, merges `(group)` folders and records invalid names and collisions. The [checker](../../design/checker.md#71-files-and-startup) resolves lexical names, aliases, module paths and the prelude. It checks access at namespace and type boundaries. A [re-export](../../conformance/modules/level-2/reexport/) keeps the original declaration's identity.

The [driver](../../packages/driver/src/project.rs) supplies dependency paths in stable order. When lookup requests a library file, the driver parses it and checks the expanded source set. Incremental invalidation of the affected folder and root tables after a change is planned.

### Entry points and initialization

The [entry role](../../packages/checker/src/entry.rs) distinguishes applications, standalone programs, modules and configuration files. The [startup check](../../packages/checker/src/startup.rs) follows the reads of each initializer, including calls and defaults. It reports cycles and retains the values needed by each entry or test. The IR records the order and which bindings are shared. Both engines observe [writes to the same exported value](../../conformance/modules/level-2/global-mutable/).

### Native (planned)

- A module-level value has a stable address. The compiler emits constant data when possible. A generated function initializes the other values before entry. Another destroys them in reverse order on normal exit.
- Module-level `use` and `mutable use` references initialize after their owners. Each refers to the original data. The same ordering applies to JavaScript.
- `export mutable` is replaced in place: an assignment destroys the old value and writes the new one at the same address.

The planned `Json.parse` implementation checks a parsed tree against the expected schema before constructing the value, with the same diagnostics as JavaScript. Native integers accept all `Int64` values. JavaScript JSON integers stop at ±(2^53 − 1). On `wasm`, the JavaScript loader supplies file and clock operations, using `node:fs` for files on Node.js.

### JavaScript

- Level 2 generates a single JavaScript module for the entry and the modules it uses. Reads and writes share the program's module-level storage.
- The planned separate-module design gives each source file a JavaScript module and uses an explicit initialization function for the program.
- In that design, an `export mutable` value is exported as an ES module live binding (`export let x`) with a generated accessor (`export const x$ref = { get v() { … }, set v(value) { … } }`). Other files read the binding directly and write through the accessor (`x$ref.v = …`).
:::
