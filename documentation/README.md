# Fa documentation

This folder contains the specification and the user documentation of the Fa language. Every Markdown file (except this README) is turned into a page of the website in `packages/website`.

The documentation is the **source of truth**: where the documentation and the implementation disagree, the documentation describes the intent, and the implementation has to catch up.

## Reading order

- [Introduction](/getting-started/introduction): what Fa is, and why.
- [Syntax basics](/getting-started/syntax-basics): comments, newlines, naming, declarations.
- [Language reference](/reference/language-reference): the whole language on one page.

## Goals of the language

Fa is a programming language designed for **both AI agents and humans**. Its syntax sits between TypeScript and Rust.

For AI agents:

- **100% type safety**: if it compiles, it works.
- **Effects in the syntax**, "à la Effect": typed errors (`throws`), typed requirements (`requires`) and typed mutations (`mutates`, `invalidates`) are part of every function signature.
- **Clear error messages**, written to be acted upon without guesswork.
- **A simple and unambiguous syntax**: one meaning per construct, one way to write it.
- **Documentation in code**: doc comments are attached to the declarations they describe.

For humans:

- **Code that is easy to read**, almost natural.
- **One language, many platforms**: write once, compile to the web, to server JavaScript runtimes (Bun, Node.js), to native code or to WebAssembly. Fa is suited for tooling, application development and game development.

Memory management:

- **Where data is stored is part of the type system** (`Person in people`): operations that move or remove elements are tracked, and an invalidated reference must be declared again before use.
- **Safe, explicit graph edges**: ordinary reference fields are relations with a declared reverse side, synchronized and cleaned up on deletion. An explicit `link` can instead name an element of a growing collection contained by the same complete owner, without a reverse side or individual deletion.
- No garbage collector, no borrow checker.

## On graphics and user interfaces

Most visual software falls into two groups:

- **interactive documents**: a user interface to create or manipulate data, where most of the work is text, input handling and responsive layout,
- **intense graphical applications**, such as games, which need a 2D/3D rendering engine and physics.

Today, the easiest way to build an interactive document is web technology (JavaScript and a modern framework like Svelte, Vue or React). Targeting it with Fa is sensible: "web" technologies are becoming less and less web-only.

So should Fa ship its own high-performance graphics library, closely tied to the language? The answer is no, for two reasons:

- graphics APIs are in the middle of a revolution, with Vulkan and Metal displacing OpenGL. It is better to wait for the next good universal framework (the next SDL or SFML) than to bet on the current moment,
- there are many graphics frameworks, each with its own specialisation. Rather than spending a lot of effort on a standard Fa framework, Fa can spend almost none on easy bindings, and let everyone use the framework they prefer.

Beyond that, the future of application development looks less like those frameworks and more like a webview:

- every client device has one, since it needs one to browse the web,
- a webview is less and less "web" and more and more a universal view: any application can be built in one,
- so an application is JavaScript or WebAssembly, connected directly to that view,
- and file system access goes through a remote server (web style) or a local one (Electron style).

The near future is JavaScript and the one after is WebAssembly: those are the two targets to focus on, with native code for tooling and games. Libraries of other languages, Rust included, are used through the C ABI.

A graphics framework may come later, once WebAssembly is mature: Fa → WebAssembly → view API, possibly reusing a Rust framework.

User interfaces are written with [components](/advanced/components), which are not tied to one of these views: a component describes elements, and a renderer displays them. The renderers planned, in order, are the DOM, the system's webview on desktop and mobile, then a renderer that draws by itself (see `design/components.md`).

## For contributors

See [repository conventions](../AGENTS.md), [build and test prerequisites](../README.md#testing-the-compiler) and the [parser guide](../packages/parser/README.md).

When changing the language, change the documentation in this folder first, then the implementation.

Writing rules for the documentation:

- every code example uses the canonical syntax described in [syntax basics](/getting-started/syntax-basics): `--` and `---` comments, double-quoted strings, tabs for indentation,
- internal links are absolute site paths without the `.md` extension, like `[errors](/values/errors)`,
- a page lives at `documentation/<folder>/<name>.md` and must be listed in `packages/website/src/lib/docs/navigation.ts`,
- a code block opened with ` ```fa planned ` shows the code of a feature that is specified but not implemented yet, which the parser may not accept: the website colors it as Fa, and the tests that read the ` ```fa ` blocks skip it. Change it to ` ```fa ` when the feature is implemented.

### Formatting code examples

Keep code in documentation and articles within 80 columns, counting a tab as four. Avoid `fa format` on examples because its 100-column width can undo these breaks.

- Break long signatures after the return type. Indent the effects on separate lines and start the body with `=>` on the next line, as in `columnType` in the [ORM guide](/guides/build-an-orm). If the parameters alone overflow, put one per line.
- Split long object literals into one field per line. Give long handlers a block with `catch error => {` and a closing `}` on its own line.

Run `bun run check:articles` in `packages/website` to check guides and articles. The [width check](../packages/website/scripts/checkLineWidth.ts) skips unlabelled output blocks and the syntax article whose examples are scored.

### Implementation details

The technical details that users of the language never see (memory layouts, algorithms, how a construct compiles to native code and to JavaScript) go in an **implementation details** section, between `:::implementation` and `:::`, at the end of the page:

````md
:::implementation
## Implementation details

### Native

- …

### JavaScript

- …
:::
````

The website removes these sections: they are written for the contributors and the AI agents who implement the language, and are only read in the Markdown files. Links to them from the rest of the documentation would be broken on the website, so the pages never link to them. The visible part of the page keeps what helps users choose and use the feature, such as the costs of the operations.
