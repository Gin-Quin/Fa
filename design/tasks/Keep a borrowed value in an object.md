---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, references, performance]
ids: []
depends-on: []
---

# Keep a borrowed value in an object

An object owns all its fields, so a value that a function receives cannot be kept in the object that the function builds:

```fa
type Tree = { nodes: Array<Integer> }
type Reader = { tree: Tree, position: Integer = 0 }

function sum = (tree: Tree): Integer => {
	mutable reader = Reader { tree } -- error: MEM004
	…
}
```

A program with a context (a parser, a checker, a printer) has three ways today, and each one costs something:

- **Copy the value**: the checker written in Fa duplicates the whole syntax tree of the program at each check.
- **Give the value beside the context** to every function. The lowering and the generators in Fa do so: `(program, module, …)` opens almost every one of their signatures.
- **Move the value into the context and take it back at the end**, which a parameter forbids.

## To decide

[A local reference can't be stored](../../documentation/advanced/owned-references.md#local-and-stored-references): this rule keeps lifetimes out of the types. An exception must stay as simple. One candidate: a field declared `use tree: Tree`, in an object that can only be a local or a parameter. The object could then not be returned, stored, given to a task nor captured by a function that lasts, as a `use` name today. The checker follows it as the reference that it holds.

Measure first what the copy costs in real programs. For the compiler in Fa it was near 1 % of a check, but a quarter of the time that the native generator takes to write the 450 units of a development build: the context of each unit owns a copy of the types of the program.

## Acceptance

- The answer is written in [owned references](../../documentation/advanced/owned-references.md), even if it is no.
- If it is yes, the checker in Fa keeps the syntax tree without a copy.
