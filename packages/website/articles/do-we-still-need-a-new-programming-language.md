# Do we still need a new programming language?

AI agents write code in any language, and the languages we already have are fast, safe and typed. So why would anyone design a new one today? A thesis, an antithesis, and a synthesis.

A good programming language is a language that helps you build software. For seventy years, the people who built software were humans in front of a screen, and the language they used changed everything: how fast they wrote the code, how many bugs they let through, and how fast the result ran. Before asking whether we still need a new language, let's look at how we got the ones we have.

## A short history of programming languages

Every language makes a bet on four qualities:

- **Productivity**: how fast you go from an idea to code that works.
- **Safety**: how hard it is to write a bug. I don't only mean security holes here, but bugs in general: a crash, a memory leak, a wrong result.
- **Performance**: how fast the program runs, and how little memory it uses.
- **Scalability**: how well the code holds when the project grows to hundreds of thousands of lines, written by dozens of people.

No language wins on all four. Each one is a different trade.

### Assembly

The first programs were written as numbers. Assembly gave names to the instructions of the processor, and that's about all it did. You control every instruction, every register, every byte of memory.

A function call takes several lines. Forget to restore a register, and the bug shows up three functions later. **Very low productivity, very low safety, excellent performance.**

### Fortran and Lisp, the two ancestors

In 1957, Fortran proved that a compiler could turn readable formulas into machine code almost as fast as hand-written assembly. A year later, Lisp invented the garbage collector: a program that frees the memory the code doesn't use anymore. Most of the history that follows is a fight between these two ideas: code close to the machine, and code that lets the machine do the work.

### C

C was created in 1972 at Bell Labs to write Unix. It brought functions, types and structures, and above all portability: the same code could be compiled for many machines.

But memory is managed by hand. Forget to free a block, and it leaks. Free it twice, or use it after freeing it, and the memory is silently corrupted. Write one element past the end of an array, and you have a security hole. Fifty years later, Microsoft and Google both report that about 70% of their serious security bugs come from this kind of mistake. **Medium productivity, low safety, excellent performance.**

### C++

C++ (1985) added classes to C, then templates, a standard library, and new patterns of programming. One of them, RAII, frees a resource automatically when the object that owns it goes away. Later came smart pointers. Productivity and safety got slightly better.

But the language never stopped growing. Each version adds features and removes almost none. Today, nobody knows all of C++, and every team uses its own subset. The complexity ate a good part of the productivity it brought. **Medium productivity, low safety, excellent performance.**

### Java

Java (1995) compiles to bytecode, run by a virtual machine on any system. And it made the garbage collector of Lisp mainstream: no more freeing by hand, no more use-after-free, no more memory corruption.

Its syntax is verbose, and it puts object-oriented programming everywhere. Everything lives in a class. At the time, objects looked like a revolution. In practice, they often made simple things complicated: the Spring framework has a real class called `AbstractSingletonProxyFactoryBean`. **Medium productivity, very good safety, medium performance**, and a good scalability thanks to its static types.

### Python

Python (1991) was a breath of fresh air. `print("Hello")` is a whole program. No compilation, no types to write, no memory to manage. It is the ideal language to prototype, and it became the language of science, then of AI itself.

The price is speed: pure Python code is often ten to a hundred times slower than C. And without types, a big project gets fragile. Rename a field, and you discover the places you forgot at runtime, sometimes in production. **Excellent productivity, good safety, poor performance, poor scalability.**

### JavaScript

JavaScript (1995) was written in ten days to animate web pages. It is in the same family as Python: dynamic, garbage-collected, easy to start with. It was slow at first. Then, in 2008, Google released Chrome with V8, an engine that compiles JavaScript to machine code while it runs. The other browsers followed, and JavaScript became one of the fastest dynamic languages. Node.js took it to the servers a year later. **Excellent productivity, good safety, good performance, poor scalability.**

### The trend

| Language | Productivity | Safety | Performance | Scalability |
| --- | --- | --- | --- | --- |
| Assembly | very low | very low | excellent | very low |
| C | medium | low | excellent | low |
| C++ | medium | low | excellent | medium |
| Java | medium | very good | medium | good |
| Python | excellent | good | poor | poor |
| JavaScript | excellent | good | good | poor |

A trend appears: we moved away from the most performant languages, to favor productivity and safety. It made sense. Computers got twice as fast every two years, and developers didn't. The time of the developer was the expensive part, and the time of the machine was cheap.

### Languages on top of JavaScript

JavaScript was the only language of the browser, so people built new languages that compile to it.

- **CoffeeScript** (2009) gave it a leaner syntax, closer to Python and Ruby. Many of its ideas, like arrow functions, ended up in JavaScript itself.
- **JSX** (2013), from React, added a syntax to write HTML inside JavaScript.
- **TypeScript** (2012) added types. It also added a lot of complexity to the language, to make the code more robust.

TypeScript won. And it is the first step back in our history. After moving from C to languages like JavaScript and Python, where your first lines of code work right away, we gave up some simplicity to get robustness. Python did the same with type hints a few years later.

### Rust and Go

In the meantime, two system languages arrived, with two different goals.

**Go** (2009) wanted a simpler C. A small language that you learn in a few days, with a garbage collector, lightweight threads, and a compiler that is fast on purpose: its authors had spent too much time waiting for C++ builds.

**Rust** (2015) wanted the safety of Java with the performance of C, and without a garbage collector. Its new approach to memory, ownership and borrowing, lets the compiler prove that the memory is used correctly before the program runs.

### The search for the sweet spot

A whole crowd of less known languages was invented along the way, all looking for the same sweet spot between productivity, safety, performance and scalability:

- **D**, a cleaner C++,
- **Nim**, the syntax of Python compiled to C,
- **Zig**, a better C with explicit memory allocators,
- **Odin** and **Jai**, made for games,
- **V**, simple and fast to compile,
- **Vale**, memory safety without a borrow checker,
- **Carbon**, Google's experimental successor to C++,
- **Gleam**, a typed functional language for the Erlang virtual machine.

And then, AI arrived. And most of us stopped writing code.

## Why we don't need new programming languages

AI can code in any language. It does it very well, and above all, it never gets tired.

**Productivity suddenly matters much less.** What took one day in a productive language, or three days in a less productive one, now takes one minute or three minutes for an AI. Nobody chooses a language to save two minutes.

**Performance still matters.** But languages like C, Rust or Zig are already as fast as it gets. They compile through the same optimizers, very close to the hardware. It is almost impossible to do better.

**Safety matters more than ever.** AI codes very well, but it is not infallible. If it writes C or Zig, there is always a risk that it lets a memory bug through. And since we don't read every line it writes anymore, we would rather choose a language where whole families of bugs can't happen: Rust, TypeScript, Swift, Kotlin, C#.

**Scalability still matters.** Even with an AI as the engineer, we want a typed codebase. Types let an agent work on a big project with much more ease. If one of its changes breaks something three folders away, the type system says so before anything runs.

And there is one more argument, maybe the strongest: **the AI already knows these languages.** Models have read billions of lines of Rust and TypeScript, and the answers to every question about them. Their ecosystems have a library for everything. A new language starts with no training data, no libraries, and no answers online.

So one language checks every box: Rust. And if you don't need its stellar performance, TypeScript, Swift, Kotlin or C# do the job.

So why invent another one?

## Why we still need new programming languages

### Simple languages work better, for agents too

Back when I still wrote code by hand, I learned new programming languages very fast. Except Rust. I fought the compiler again and again. I had to learn far too many concepts just to manage my mutations. Should I use a `Cell`, a `RefCell`, a `Box`, an `Rc`, an `Arc`, a `Weak`, a `Mutex`, a `Cow`?

Want a funny example? Here is a tree whose nodes know their parent, in Rust:

```rust
struct Node {
	name: String,
	parent: Option<Weak<RefCell<Node>>>,
	children: Vec<Rc<RefCell<Node>>>,
}
```

Every word of these types is a concept to learn, and a decision to get right.

AI makes mistakes too. Each concept is one more chance to pick the wrong one, and each fight with the compiler is one more turn of the loop, paid in time and tokens. Sometimes the agent finds a way out that compiles: a `.clone()` everywhere, or an `Arc<Mutex<…>>` around everything. The code works, and the cost is hidden.

A simple language is a language that works better. This is one of the reasons that pushed me to build Fa. Here is the same tree in Fa:

```fa
type Tree = {
	nodes: Pool<Node> = []

	type Node = {
		name: String
		parent: (Node in nodes)?
		children: Pool<nodes->parent>
	}
}
```

The nodes live in a collection. `parent` points at a node of this collection, and `children` is declared as the other side of `parent`, so the compiler keeps both sides consistent, and a link can never point at a deleted node. There is no pointer type to choose.

### A short loop

The second point is the speed of development. After each change, an agent has to compile and test the new code. If it doesn't work, it compiles and tests again. A task can take fifty turns of this loop, so the time of one turn is the speed limit of the agent.

Rust is known for its long compile times. Fa is designed for short cycles: the code can be checked without being built, and only what changed is analyzed again. On a generated project of 1,000 files of 500 lines, the Fa language server checks an edit in the body of a function in 129 milliseconds. During development, `fa develop` swaps the edited modules in the running program instead of restarting it.

### One language for everything

Then there is universality. Rust is very fast, but nobody uses Rust to build a web page that needs good SEO. TypeScript is amazing, but it is far too slow for tooling or high-performance servers: Microsoft itself rewrote the TypeScript compiler in Go, to make it ten times faster.

Fa compiles to native code, to WebAssembly, and to JavaScript for the browser, Bun and Node.js. Whatever the use and the final platform, the same language fits the situation. Use Fa for your APIs, your servers, your web pages, your desktop and phone apps, and even your game engines!

### A simple language forces good decisions

An agent writes the most common way to do something. In most languages, the most common way is the slow one: every object is allocated alone on the heap, linked to the others by pointers, and freed one at a time. The fast version, with pools and arenas, is written later by a specialist. An agent won't write it unless someone asks, and when nobody reads every line, nobody asks.

In Fa, [the default way is the fast way](/articles/what-makes-a-good-programming-language-when-ai-is-coding#6-optimized-by-default). There is no `new`. An object lives inline: in a local value, in a field of another object, or in a collection, like the `Pool` of the tree above. On native targets there is no garbage collector, and nothing to free by hand. The question is no longer *“When should I free this object?”* but *“Where should I put it?”*

The language also refuses the mistakes that an agent makes easily and that a reviewer misses easily. A copy of a collection that costs something must be written `copy`. Changing a collection while a loop goes through it doesn't compile. A function that changes one of its parameters must say so in its signature, with `mutates`.

The language forces the agent to write what an expert would have written.

## Conclusion

Yes, creating a new programming language matters less than it did a few years ago. Productivity used to be the main reason to switch languages, and AI made it almost free. Today, you can get more or less any result you want with any language.

But the bar didn't disappear, it moved. A language is no longer judged by how fast a human types it, but by how few mistakes an agent can make with it, how fast it checks the agent's work, and how many places it can run. On these points, the languages we have were designed for another world, and there is still room to do better.

A new language also has to earn its place: it starts with no training data and no ecosystem. Fa answers by looking like the languages the AI already knows, and by being simple enough to fit in an agent's context.

So you can build your next project with any language. But you can build it better with a more modern one, and it will save you time, tokens, and bugs.

Fa is in active development: the [introduction](/getting-started/introduction) is the place to start.
