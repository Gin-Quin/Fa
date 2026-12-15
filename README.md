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

Fa already checks, compiles and runs programs on Bun, Node.js, the web, native code and WebAssembly. The toolchain includes a test runner, formatter, language server, packages, workspaces and hot reloading.

Fa is still experimental: expect bugs and breaking changes. Some combinations of references, tasks and reactivity still have correctness and memory-safety bugs; compilation is not yet a guarantee of correct execution. UI components and their renderers are specified but not implemented. See the [task notes](design/tasks/) for known limitations.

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

## Getting started

On Linux x86-64, follow [installation](documentation/getting-started/installation.md) to use a locally built archive with Bun and LLVM included, then skip to [Hello world](#hello-world). See [packaging](scripts/packaging.md) to produce the archive.

### Building from source

Install [Rust](https://rustup.rs) to build the compiler and [Bun](https://bun.sh) to run programs with the default target, run tests and use development mode. LLVM is optional for JavaScript targets.

From a checkout of this repository:

```bash
cargo build -p fa --release
export PATH="$PWD/target/release:$PATH"
```

### Hello world

Save this as `hello.fa`:

```fa
console.log("Hello, world")
```

```bash
fa check hello.fa
fa run hello.fa
fa build hello.fa --target=node
node build/node/main.js
```

`fa run` uses Bun by default. The Node.js command needs Node.js installed. For a larger project, `fa new package hello` creates a package; inside it, use `fa test` for tests and `fa develop` for hot reloading.

See [installation](documentation/getting-started/installation.md) for native and WebAssembly setup, editor support and the command list.

## Browsing tasks

Run `just tasks list` to see the [task notes](design/tasks/) in priority order. See [the CLI examples](AGENTS.md#task-cli) for filters and full text.

In Obsidian, open the repository root as a vault and open [tasks.base](design/tasks.base). **Table** shows all tasks. **Next** shows open tasks ranked P1 through P5. **By tag** groups by the first tag. Filter the **Tags** column in **Table** to match any tag. **Board** uses the optional [Kanban Base](https://community.obsidian.md/plugins/kanban-base) plugin. Dragging a card between columns updates its `status`.

## Testing the compiler

Run `just test` from the repository root with `just` and `jq` installed. Install Bun and Node.js for the JavaScript targets. The [test runner](scripts/test-workspace.sh) runs up to three test binaries concurrently by default (`FA_TEST_JOBS`). It keeps the 20 most recent failure logs in `target/test-failures/`. Use `just test -p fa-parser` to select a package or `just test --light` to omit the heavy suites.

- **Native and WebAssembly** — Set `LLVM_SYS_181_PREFIX` before building or the LLVM tests are skipped. On Debian or Ubuntu, run `just setup-llvm` and export the variable it prints. To regenerate the C runtime IR, install Clang 18 too with `FA_LLVM_WITH_CLANG=1 scripts/setup-llvm.sh`. If the loader cannot find `libLLVM-18.so.18.1`, add the local library directory to its search path (default x86-64 installation below).

  ```bash
  export LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  ```

- **Static LLVM on Linux** — With LLVM configured as above and development libraries for zlib, zstd, libxml2 and tinfo available, run [`scripts/test-static-llvm.sh`](scripts/test-static-llvm.sh) to build the release binaries and check their dependencies, the standalone CLI, native JIT, linked executable and WebAssembly output.

- **Website** — Run `cargo build -p fa-parser` before [checking the landing page snippets](packages/website/README.md#commands). The check uses `target/debug/fa-parser`.

See [compiler tests by component](design/compiler-architecture.md#testing) for focused checks and full test suites.
