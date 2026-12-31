---
status: todo
priority: P2
milestone: alpha
area: Compiler
tags: [checker, moves, bug]
ids: []
depends-on: []
---

# Refuse to read a list whose item was taken by find

`find` takes the item out of a list at its last use. Here the list is read again later, so the item cannot move, but the checker accepts the program and the lowering stops:

```fa
type Function = { name: String, locals: Array<Integer> }
type Program = { functions: Array<Function>, count: Integer }

function programOf = (text: String): Program =>
	Program { functions = [Function { name = "show", locals = [text.length] }], count = 1 }

for text in ["a", "b"] {
	let program = programOf(text)
	let show = program.functions.find((known) => known.name == "show")
	assert show is not none
	assert show.locals.length == 1
	let counts = [1].filter((count) => count == program.count)
	assert counts.length == 1
}
```

```
internal compiler error: the lowering gave an invalid program
  AssignedBeforeRead: "program" may be unassigned
```

The function given to `filter` reads another field of `program`. Either only `program.functions` moves, and the program is right, or the use is refused with `MEM004`.

## Acceptance

- Both compilers give the same answer, with a case in `packages/checker/tests/cases` or in `conformance/`.
