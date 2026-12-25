# Hello world

## A standalone file

After [installing Fa](/getting-started/installation), try a one-line program. Put it in `hello.fa`:

```fa
console.log("Hello, World!")
```

and run it:

```bash
fa run hello.fa
```

In a standalone file, top-level statements run in order, top to bottom.

## Adding a function

```fa
function greet = (name: String): String => "Hello, {name}!"

console.log(greet("World"))
```

Three things to notice:

- a function is declared with `function`, like any other value is declared with its keyword,
- `{name}` interpolates: every string in Fa is a template string (write `{{` and `}}` for literal braces),
- the return type could have been left out, because the body is a single expression.

## Reading an argument

The top level of a standalone file sees an implicit `arguments`, an `Array<String>` holding the command-line arguments given after the file name:

```fa
let name = arguments.get(0) ?? "World"

console.log("Hello, {name}!")
```

```bash
fa run hello.fa Ada
# Hello, Ada!
```

The compiler cannot know how many arguments there will be, so `arguments.get(0)`, the first argument, returns an optional `String?`, and `??` supplies the fallback. Fa will not let you read a value that might not be there without saying what happens if it is not.

## Growing into a package

Create a package with a library for the greeting and an application that calls it. The commands below use a shell with `mkdir`. Create the files shown in the tree as you go, starting with `package.fa`.

```bash
mkdir -p hello/library hello/application
cd hello
```

```
hello/
├── package.fa
├── library/
│   └── greet.fa
└── application/
    └── main.fa
```

`package.fa` is the configuration of the package. It is a regular Fa file that exports an object:

```fa
-- package.fa
export = {
	name = "hello"
	version = "0.1.0"
	targets = ["bun"]
}
```

Each file exports exactly one value, named after the file:

```fa
-- library/greet.fa
export function = (name: String): String => "Hello, {name}!"
```

The entry point is the function exported by `application/main.fa`:

```fa
-- application/main.fa
export function = () => {
	console.log(library.greet("World"))
}
```

The path `library.greet` selects `library/greet.fa` from the application. You can call it directly or give it a local name with `use greet = library.greet`. See [modules](/architecture/modules).

Check the complete package, then run it from `hello/`.

```bash
fa check
fa run
```

## Adding a test

Tests live next to the code they test, in files ending in `.test.fa`. Use `folder.greet` to call the greeting in the same folder.

```fa
-- library/greet.test.fa
test "greets by name" {
	assert folder.greet("Ada") == "Hello, Ada!"
}
```

You can also write `use greet = folder.greet` above the test and call `greet("Ada")`. See [import rules](/architecture/modules#import-rules).

```bash
fa test
```

See [testing](/architecture/testing).

## Building it

```bash
fa build
```

This writes `build/bun/main.js`. The built application prints the same `Hello, World!` greeting.

```bash
bun build/bun/main.js
```

## Where to go next

- [Syntax basics](/getting-started/syntax-basics): the mechanical rules
- [Declaring values](/values/declaring-values): `let`, `mutable`, `use`
- [Errors](/values/errors): how Fa handles failure
- [Memory management](/advanced/memory-management): where your objects live
- [Build your application](/guides/build-your-application): a longer walkthrough
