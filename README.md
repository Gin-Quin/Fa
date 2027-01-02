# Fa

Fa is a programming language designed for **both AI agents and humans**.

Agents get a language they can't get wrong without the compiler noticing: strict types, typed errors, requirements and mutations, clear diagnostics and an unambiguous grammar.
Humans get code that reads almost like natural language, and that runs everywhere: web, server, native, WebAssembly.

Syntax-wise, Fa sits between Rust and TypeScript.

```fa
-- Load the score of the current user.
function loadScore = (): Integer throws ApiError requires session: Session => {
	let response = try fetchScore(session.user.id)
	response.score
}
```

## Status

The compiler is being rebuilt from a clean base, one language level at a time. Each step lands with its tests before the next one starts. The [compiler architecture](design/compiler-architecture.md) describes the pipeline and where the rebuild stands.

[Level 0](design/tasks/Run%20the%20conformance%20programs%20of%20level%200%20on%20every%20engine.md), [level 1](design/tasks/Implement%20language%20level%201.md), [level 2](design/tasks/Implement%20language%20level%202.md) and [level 3](design/tasks/Implement%20language%20level%203.md) run on the reference interpreter, on Bun and in [native code](design/tasks/Implement%20language%20level%204.md). Level 2 includes multi-file modules, packages, generics, methods, function values, destructuring, maps and sets. Level 3 adds [references](conformance/level-3/references/), [moves](conformance/level-3/moves/), [effects](conformance/level-3/effects/), [requirements](conformance/level-3/requirements/), recursive types and [destructors](conformance/level-3/destroy/). The documentation also covers planned features.

Use [explicit paths](documentation/architecture/modules.md#import-rules) to reach another file. For example, call `folder.greet("Ada")` or declare `use greet = folder.greet`. The path `root.greet` always starts at the source root. Package dependencies live under `deps`.

Run the [scoreboard](conformance/modules/level-2/scoreboard/main.fa) to try a program split across three files.

```sh
cargo run -p fa -- run conformance/modules/level-2/scoreboard/main.fa
```

The [single-file report](conformance/level-1/field-facts/report.fa) shows a smaller program. The [compiler journal](design/journal.md) records the rebuild. The previous implementation remains in the history up to `bdd0f5c22`.

## Built for AI agents

### 100% type safety

Like Rust, Fa has no escape hatch: no `any`, no unchecked casts, no `null` surprises. **If it compiles, it works.**
An agent can rely on the compiler as its feedback loop instead of on runtime testing.

### Effects in the syntax, "à la Effect"

Fa brings the ideas of the [Effect](https://effect.website) TypeScript library directly into the language, with no wrappers, generators or pipes to learn.
Every function signature tells you everything it can do:

- **Typed errors** (`throws`): there are no exceptions. Errors are values declared in the signature, and the compiler makes sure each one is either propagated with `try` or handled with `catch`.
- **Typed requirements** (`requires`): dependencies are passed implicitly through the call stack, but they are part of the signature. Calling a function without providing what it requires is a compile error.
- **Typed mutations** (`mutates`, `invalidates`): a function declares what it modifies, down to a field or an element, and which references it can invalidate.

```fa
type ApiError = Errors {
	NetworkError = { message: String }
	TimeoutError = { duration: Integer }
}

type Session = {
	user: { id: String, name: String }
}

function greet = () requires session: Session => {
	console.log("Hello, {session.user.name}!")
}

function main = () throws ApiError => {
	provide Session = { user = { id = "42", name = "Ada" } }

	greet() -- the session is provided implicitly

	-- `try` propagates the error if the call fails
	let score = try loadScore()

	-- `catch` handles it
	let scoreOrZero = loadScore() catch error => 0
}
```

### Clear error messages

Diagnostics explain what went wrong, where, and how to fix it. They are written to be acted upon by a human or an agent without guesswork.

### Simple, unambiguous syntax

Every construct has a single meaning and, as much as possible, a single way to be written. There are few keywords, no context-dependent parsing and no hidden rules, which makes Fa easy to read and easy to generate.

### Documentation in code

Documentation is part of the language, not a convention on top of it. A comment written right above a declaration is its documentation: it is attached to the declaration and is available to the compiler, the language server and the tooling, so agents always find the documentation right next to the code they work on.

## Built for humans

### Code that reads naturally

Fa favors words and simple operators over symbols. Code should read almost like a sentence:

```fa
for person in persons {
	if person.age is 18 {
		console.log("Welcome to adulthood, {person.name}!")
	}
}
```

### One language, many platforms

Fa is a **universal language**: write your code once, then compile it to **JavaScript** (browser, Bun, Node.js), **native** code or **WebAssembly**. Libraries written in C, Rust or any language that speaks the C ABI are called from Fa through [foreign files](documentation/advanced/foreign-code.md).

The same code base can power your tooling, your applications and your games.

## A new take on memory management

Fa has no garbage collector and no borrow checker, yet it is 100% memory-safe. It relies on two concepts.

### Where data lives is part of the type

When you reference an element of a collection, its type says where it is stored. The compiler tracks the operations that can move or remove elements, as precisely as it can: after one of them, the references it may have broken must be declared again before being used.

```fa
mutable persons: Array<Person> = [{ name = "Ana" }, { name = "Bao" }, { name = "Cleo" }]

use someone = persons[1] -- type: `Person in persons`
someone.name = "John" -- fine: modifying an element keeps the references valid

persons.pop() -- fine: `pop` only invalidates the last element

persons.push({ name = "Dan" }) -- `push` may reallocate the array: every reference into `persons` is invalidated

console.log(someone.name) -- error: `someone` was invalidated by `persons.push`: declare it again with `use someone = persons[...]`
```

### Safe, explicit relations instead of weak pointers

A field that references another object names the collection it lives in, and is one side of a **relation** whose other side is declared too. The compiler keeps both sides in sync, and deleting an object cleans up every relation it was part of, so no reference is ever left dangling.

```fa
mutable people: Pool<Person> = []

type Person = {
	name: String
	bestFriend: (Person in people)?
	bestFriendOf: Pool<people->bestFriend> -- the people whose `bestFriend` is me
}

use ana = people.add({ name = "Ana" })
use bao = people.add({ name = "Bao" })

ana.bestFriend = bao -- `bao.bestFriendOf` is updated automatically
people.delete(bao) -- `ana.bestFriend` becomes `none`
```

## Documentation

The full documentation lives in [`documentation/`](documentation) and is published by the website in [`packages/website`](packages/website).

## Building and testing

Install [Rust](https://rustup.rs), [Bun](https://bun.sh) and [just](https://just.systems). The [native engine](design/native-code.md) also needs a C compiler. `rustup` installs the version of Rust that [rust-toolchain.toml](rust-toolchain.toml) names, with its LLVM tools.

```bash
cargo build --workspace
just test
```

`just test` runs every test of the workspace. Use `cargo test -p fa-parser` to select a package.

- **Website** — Run `cargo build -p fa-parser` before [checking the landing page snippets](packages/website/README.md#commands). The check uses `target/debug/fa-parser`.
- **Conformance programs** — [`conformance/`](conformance/README.md) holds the programs that every engine must run with the same result.

## Browsing tasks

The [rebuild](design/compiler-architecture.md) proceeds one language level at a time. Level 4, the native engine, is complete, and so are the [incremental builds](design/incremental-compilation.md) in one process. [Tasks](design/tasks/Implement%20language%20level%205.md) and [reactivity](design/tasks/Implement%20language%20level%206.md) run on every engine, and [components](design/tasks/Implement%20components.md) come next. Each [task note](design/tasks/) holds one action, its priority and its direct prerequisites.

| Find | Command |
| --- | --- |
| Ready work in priority order | `just tasks list --status todo` |
| Completed integrations and review cases | `just tasks read --tag integration --status done` |
| Incremental compilation | `just tasks list --tag incremental` |
| Every task | `just tasks list` |

In Obsidian, open the repository root as a vault and open [tasks.base](design/tasks.base). **Next** shows ready work. **Incremental** groups the open tasks about incremental builds by status. **Blocked** shows prerequisites. **Table** includes completed work. **By tag** groups by the first tag. The optional [Kanban Base](https://community.obsidian.md/plugins/kanban-base) plugin lets you change a task’s status by dragging its card on **Board**.

Use the [frontmatter and CLI conventions](AGENTS.md#task-notes) when editing notes. Reserve `todo` for ready work. Keep unscheduled work in `backlog` and use `blocked` for an identified obstacle. When a change reaches `main`, record the result and verification in the [journal](design/journal.md), mark the task `done` and review its dependents.

Run `bun test ./scripts/tests` to check the CLI, note metadata and task dependencies.
