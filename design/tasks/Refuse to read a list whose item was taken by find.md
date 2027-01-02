---
status: done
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

## Result

The program is right, and both compilers accept it. Only `program.functions` moves. The function given to `filter` borrows `program`, which has lost this field, and reads another one. The ownership pass knew it, but the validator of the intermediate representation [asked for the whole value](../intermediate-representation.md#ownership-modes).

- Programs: [`capture-after-move.fa`](../../conformance/level-3/moves/capture-after-move.fa), the same with [a resource](../../conformance/level-3/destroy/capture-after-move.foreign.fa) and [in the representation](../../conformance/ir/level-3/capture-after-move.ir).
- A function that reads the field that moved is [still refused](../../conformance/level-3/moves/capture-after-move-error.fa) (`MEM004`).
