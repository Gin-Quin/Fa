# Installation

:::caution
Fa is experimental. The level 3 compiler runs standalone programs, packages and tests on Bun. The language reference also describes features planned for later levels.
:::

## Building from source

Install [Rust and Cargo](https://rustup.rs) and [Bun](https://bun.sh). Start in a checkout of the [Fa repository](https://github.com/Gin-Quin/Fa). From its root, build the compiler and add it to the current shell’s search path.

```bash
cargo build --locked -p fa --release
export PATH="$PWD/target/release:$PATH"
fa version
fa help
```

The executable is `target/release/fa`. It looks for `bun` on the `PATH` and then in `~/.bun/bin`. Building the compiler does not require the website dependencies.

## Your first file

In a directory of your choice, create `hello.fa`.

```fa
console.log("Hello, World!")
```

Check the file and run it.

```bash
fa check hello.fa
fa run hello.fa
```

A successful check writes nothing when there are no warnings. The second command prints `Hello, World!`. To keep the generated JavaScript and run it again, use the Bun target.

```bash
fa build hello.fa
bun build/bun/hello.js
```

A standalone build takes its output name from the source file. A [package](/architecture/packages) application writes `build/bun/main.js` by default.

Follow [Hello world](/guides/hello-world) to add arguments, move a function into a library file and test it. [Build your application](/guides/build-your-application) combines several modules in a command-line tool.

## Commands

| Command | What it does |
| --- | --- |
| `fa check` | Check the current package or workspace, including its tests |
| `fa run hello.fa Ada` | Run a standalone file with `Ada` as its first argument |
| `fa run` | Run the selected application on Bun |
| `fa build` | Write the JavaScript for the selected applications |
| `fa test` | Run [tests](/architecture/testing) with fresh state for each test |
| `fa format --check` | List files that need formatting without rewriting them |
| `fa format` | Format the selected files or project |
| `fa help` | Show the options available in this build |

Inside a [workspace](/architecture/workspaces), use a package name to select one member. For example, `fa run scores -- "Ana,90"` passes a single argument to the `scores` application.

For a second way to run a standalone file, use `fa compiler interpret hello.fa`. This runs the compiler’s intermediate representation in the reference interpreter. `fa compiler ir hello.fa` prints that representation.

## Native and WebAssembly targets

The current build emits JavaScript for Bun. The native engine is scheduled for level 4. Browser, Node.js and WebAssembly outputs are also planned. The [target list](/architecture/packages#targets) describes the intended outputs.

## Editor support

Use `fa check` and `fa format` from your editor’s task runner. The current workspace builds the command-line compiler. A language server and a bundled installer are planned separately.
