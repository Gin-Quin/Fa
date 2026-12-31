---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, effects, performance]
ids: []
depends-on: []
---

# Remember an answer in a value that is only read

A method that keeps what it computed has to declare it, and so does each function that calls it:

```fa
type Table = {
	values: Array<Integer>
	known: Map<Integer, Integer> = []

	function total = (self, count: Integer): Integer => {
		…
		self.known[count] = total -- error: EFF003
	}
}
```

With `mutates self.known`, the effect goes up to every caller, and a value that is only lent cannot answer at all. A `Mutex` does not help: `lock` is `async`, and copies of the value would share it.

The checker written in Fa meets it with the types of a program. Whether a type holds a function, what its end runs, or which category owns it are questions asked for each local, and the lowering can only read the types. The checker therefore computes some answers for all the types in advance, and the others again each time. The checker in Rust keeps them in a table behind its `&self`.

## To decide

What the field would promise. It must change nothing that a program can see: two calls give the same result with or without the table. One candidate: a function declared as remembered by its type, `@remember function total = (self, count: Integer): Integer`, where the compiler owns the table, empties it when a field that the function reads changes, and leaves it out of copies, equality and display. The checker already knows that the function has no effect.

## Acceptance

- The answer is written in [effects](../../documentation/functions/defining-functions.md#mutating-parameters), even if it is no.
- If it is yes: no wrong answer after a change of the value, with several threads too.
