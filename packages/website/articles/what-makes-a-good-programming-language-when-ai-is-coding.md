# In a world where AI is coding, what makes a good programming language?

Programming languages were designed for people who type code. Today, more and more code is written by AI agents, and read by people. This changes what a good programming language is.

An agent doesn't program like we do. It never gets tired of typing, and it has read more code than any of us ever will. But it has never seen your project before, it forgets everything between two sessions, and it works in a loop: write, compile, read the errors, fix.

The human changed jobs too. We write less, and we read a lot more: someone has to review what the agent wrote.

So the costs moved. Writing code costs almost nothing. Reading it, checking it and waiting for the compiler are what cost now. A language made for this world should follow six rules. I use Fa, the language I am designing, to show what each of them looks like.

1. **Unambiguous.** There is one way to write each thing, and each character has one meaning.
2. **Readable.** Words are written in full, since abbreviations no longer save anything.
3. **Not too different from the languages the AI knows.** An agent can write it before any model has been trained on it.
4. **Good error messages.** Each one says what is wrong, where, and how to fix it.
5. **A fast incremental loop.** Compiling again after one change takes milliseconds, even on a big project.
6. **Optimized by default.** The most natural way to write a program is also the fast one, and the dangerous mistakes don't compile.

## 1. Unambiguous

When a language has two ways to write the same thing, somebody has to choose. A team of humans chooses once, writes it in a style guide, and adds a linter to enforce it. An agent chooses again at every line, from whatever it sees around, so the same agent writes one form in a file and the other form in the next.

Look at how TypeScript declares things:

```ts
const answer = 42;

type Point = { x: number; y: number };

interface Named {
	name: string;
}

enum Color {
	Red,
	Green,
	Blue,
}

namespace geometry {
	export const origin: Point = { x: 0, y: 0 };
}

function double(value: number): number {
	return value * 2;
}

const triple = (value: number): number => value * 3;
```

A value and a type alias are declared with `=`. An interface, an enumeration and a namespace are not. A function is declared with the `function` keyword, or it is an arrow function stored in a constant, and both are common.

Special characters have the same problem:

```ts
const point: Point = { x: 1, y: 2 };
const { x: left } = point;
```

The first `:` gives a type to `point`. The next two give a value to `x` and to `y`. The last one renames: it declares a constant called `left`. Three meanings for one character. Following the same logic, `const { name: string } = user` doesn't declare a `name` of type `string`: it declares a constant called `string`.

In Fa, every declaration has the same shape: a keyword, a name, an optional type, then `=` and a value.

```fa
let answer = 42

type Point = { x: Float, y: Float }

type Color = Enum { red, green, blue }

namespace geometry = {
	let origin: Point = { x = 0.0, y = 0.0 }
}

function double = (value: Integer): Integer => value * 2
```

There is one way to write a function. And each character keeps its job: `:` always gives a type, `=` always gives a value, and renaming is a word.

```fa
let point: Point = { x = 1.0, y = 2.0 }
let { x as left } = point
```

A rule without exceptions is also a rule that can be learned from one sentence. “A declaration is a keyword, a name, `=` and a value” covers the cases the agent has never met. Five special cases have to be met five times.

### What about syntactic sugar?

Sugar was invented to save typing. A shorter form for a common pattern was a good deal when a human typed it a hundred times a day.

An agent doesn't type. For sugar, only one argument is left: this form reads better. And a second form is never free, since every reader has to know both, and every writer has to choose.

So my rule is the following. Sugar is welcome when it makes the code easier to read and can't be confused with anything else. It is forbidden when it creates an ambiguity, or a second way to get the same effect.

Fa still has a few shorthands, like `String?` for `String | None`. They stay only where they pass this test.

## 2. Readable

`fn`, `def`, `func`, `pub`, `impl`, `mut`, `str`, `Vec`, `i32`. Abbreviations come from a time when every character was typed by hand. They were good for writing fast, and they have always been bad for reading: each of them has to be learned before it can be read.

An agent doesn't count keystrokes, it counts tokens. In the vocabulary of today's models, a common word like `function` is one token, exactly like `fn`. The short form saves nothing anymore. What it costs the reader is still there.

Here is the same function in Rust and in Fa, taken from [the article about syntax](/articles/how-to-design-a-programming-language-the-syntax):

```rust
fn total(items: &[Item]) -> f64 {
	items
		.iter()
		.map(|item| item.price * item.quantity as f64)
		.sum()
}
```

```fa
function total = (items: Array<Item>): Float => {
	items.map((item) => item.price * Float(item.quantity)).sum()
}
```

Fa writes `function`, `mutable`, `Integer` and `String` in full. It also prefers words to symbols where a word exists: `and`, `or`, `not`, `is none`.

```fa
if user is not none and not user.isBanned {
	console.log("Welcome {user.name}")
}
```

The person who reviews this code may not be a specialist of the language. In a world where agents write the code, the reader's attention is the rarest resource of a project, and the language should spend the writer's effort to save it.

## 3. Not too different from the languages the AI knows

A new language has a problem that the older ones never had: the models have not read a single line of it.

Until there is enough Fa code in the world to train on, an agent writes Fa like a developer who discovered it this morning: with what it knows from other languages, and the documentation it was given. Everything that looks like something it already knows is free. Everything else has to be taught in its context, at each session.

This is why the syntax of Fa sits between TypeScript and Rust:

| What | In Fa | Known from |
| --- | --- | --- |
| Lambdas | `(item) => item.price` | TypeScript, C# |
| Object types | `type Item = { name: String }` | TypeScript |
| Generics | `Array<String>`, `Map<String, Integer>` | TypeScript, Rust, Java, C# |
| Optionals | `user?.name ?? "anonymous"` | TypeScript, C#, Swift |
| Loops | `for item in items { ... }` | Rust, Python, Swift |
| Asynchronous code | `async`, `await` | most of them |

This rule weighed in a change of Fa. Its first version wrote generics with parentheses, `Array(Integer)`, like a function call. It was coherent: a generic type is a function that returns a type. Fa writes `Array<Integer>` now, and one of the arguments was that most of the languages an agent has read write generics with angle brackets.

Being familiar doesn't mean copying everything, or the first rule would be lost. Among the familiar forms, Fa keeps one. The arrow function is known by everyone, so it is the only way to write a function, and `function double = (value) => value * 2` is made of two pieces that an agent already knows.

And where Fa is different, the difference has to be loud. An agent will write the habits of other languages, so each habit has to be a compile error that gives the Fa way:

```
`&` is not an operator: use `and`, `or`, `not` for booleans, and the methods of integers for bitwise operations

Strings are written between double quotes, like "text"

expected a `Boolean`, found an `Integer`: compare it, ex: `value > 0`

`count` is declared with `let`: declare it with `mutable` to assign it
```

The documentation is made for this too. The [language reference](/reference/language-reference) holds the whole language on one page that fits in the context of an agent, and the [Fa for…](/fa-for/fa-for-typescript-developers) guides map seven languages onto Fa.

## 4. Good error messages

For a human, an error message is a hint. For an agent, it is a prompt: the only thing the compiler ever says to it, read at every turn of the loop.

A vague message costs a human a search on the web. It costs an agent a wrong guess and one more turn. Sometimes it costs more: the agent finds a way around the error that hides the bug.

A good message says three things: what is wrong, where, and how to fix it. Take this program:

```fa
mutable scores = [3, 8, 1, 9]
use best = scores[1]
scores.push(4)
console.log(best)
```

`best` is a reference to an element of the array, and `push` may move the array to grow it. In C++, the same program compiles, and may read freed memory. Here is what the Fa compiler answers:

```
scores.fa:4:13: error[REF001]: `best` was invalidated by `scores.push` (line 3): declare it again with `use best = scores[1]`
  4 | console.log(best)
    |             ^^^^
```

The message names the cause and its line, then gives the line to write. Most Fa diagnostics have this shape, a problem then a fix:

```
`Integer.parse(text)` can fail with `ParseError`: use `try` to propagate the error, or `catch` to handle it

this value may be `none` (`String?`): use `?.length`, or check it first
```

Every diagnostic has a code, and `fa check --format=json` prints one JSON object per diagnostic for the tools that read them.

Not every message is at this level yet. Write `const limit = 3`, and today's compiler answers that `const` is not declared, when it should say to write `let`. These are bugs to fix, like a wrong result.

## 5. A fast incremental loop

A human compiles when a piece of work is done. An agent compiles after almost every edit, dozens of times for one task. With a build of 30 seconds, 50 turns of the loop are 25 minutes of waiting. The time to compile again after one change is the speed limit of the agent.

It has to stay short on big projects, and this is decided by the design of the language more than by the compiler:

- **A file is a module.** Each Fa module exports one thing. Explicit paths such as `folder.parse` and `root.parse` keep a call bound to its intended module when a neighbor is added.
- **A module is read through its interface.** The other files only see what it exports: its types and its signatures. A signature says everything a caller needs to know, including the errors (`throws`) and the mutations (`mutates`).
- **A change stops where the interface stops changing.** When the body of a function changes, only its file is analyzed again. When a signature changes, the files that read it are analyzed again, in parallel.

On a generated package of 1,000 files of 500 lines, the language server measures:

| Edit | Time |
| --- | ---: |
| The body of a function, in a module used across the package | 129 ms |
| The interface of the same module | 311 ms |
| A module that no other reads | 167 ms |

Half a million lines, and an edit is checked in less than a third of a second. The whole package is checked from scratch in 5.5 seconds, with 182 MB of memory, and this memory doesn't grow with the project.

The same idea applies to running the code. During development, [`fa develop`](/architecture/hot-reloading) replaces the edited modules in the running program instead of restarting it.

There is work left. This incremental run lives in the language server: on the command line, `fa check` still analyzes the whole package at each run.

## 6. Optimized by default

An agent writes the most common way to do something. In most languages, the most common way is the slow one: every object is allocated alone, somewhere on the heap, linked to the others by pointers, and freed one at a time by a garbage collector or a counter. The fast version comes later, written by a specialist with pools and arenas. An agent won't write it unless someone asks, and when nobody reads every line, nobody asks.

So the default way has to be the fast way. Fa has no `new`. An object lives inline: in a local value, in a field of another object, or in a slot of a collection. To have many objects, you put them in a collection.

```fa
type Particle = { x: Float, speed: Float }

mutable particles: Pool<Particle> = []

use first = particles.add({ x = 0.0, speed = 1.5 })
particles.add({ x = 4.0, speed = 0.5 })

for particle in particles {
	particle.x += particle.speed
}
```

The particles are stored side by side in the memory of the pool, and built directly in it. When the pool goes away, they are all freed at once. On native targets there is no garbage collector, and there is never anything to free by hand. The question is no longer *“When should I free this object?”* but *“Where should I put it?”*, and each [collection](/advanced/memory-management) answers it with the storage suited to its usage.

The language “forces” you to write what an expert would have written.

It also forbids the mistakes that smell. There are three that an agent makes easily and that a reviewer misses easily.

**Copying a collection without saying it.** In JavaScript, `backup = scores` gives two names to one array. In C++, it copies every element. In Fa, the last use of a collection moves it, which costs nothing, and keeping both needs the word:

```fa
mutable scores = [3, 8, 1, 9]
mutable backup = copy scores
backup.push(4)
```

A copy that costs is a copy you can see.

:::note
The rule about copies is specified, and its check is being added to the compiler. The two messages below are printed by today's compiler.
:::

**Changing a collection while a loop iterates over it.** Depending on the language, this is an exception at runtime, a loop that visits the new elements, or undefined behavior.

```fa
mutable scores = [3, 8, 1, 9]

for score in scores {
	if score < 5 {
		scores.push(score * 2)
	}
}
```

```
scores.fa:5:3: error[REF012]: this call changes `scores` while the loop iterates over `scores`: collect the changes, and apply them after the loop
  5 | 		scores.push(score * 2)
    | 		^^^^^^^^^^^^^^^^^^^^^^
```

**Changing a parameter without declaring it.**

```fa
function addBonus = (scores: Array<Integer>, bonus: Integer) => {
	for score in scores {
		score += bonus
	}
}
```

```
addBonus.fa:3:3: error[EFF003]: `scores` is not declared as mutated: add `mutates scores` to the signature of `addBonus`
  3 | 		score += bonus
    | 		^^^^^^^^^^^^^^
```

With `mutates scores` in the signature, a reader knows what a call can change without opening the function. For an agent, it means fewer files to read before it can change one safely.

## What changes, and what doesn't

None of these six rules is new. Every one of them was already good for humans.

What AI changes is their weight. As long as humans typed the code, each rule was balanced against the comfort of the writer: a shorter keyword, a second syntax for the common case, an implicit copy to keep the code light. The writer's comfort no longer counts. What counts is what the reader understands, what the compiler can check, and how fast the loop turns.

The rules still pull against each other. The third one asks to look like the existing languages, and the first one forbids copying their ambiguities. A language is still a balance, with new weights.

Fa is my attempt at this balance. It is in active development: the [introduction](/getting-started/introduction) is the place to start.
