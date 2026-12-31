---
status: backlog
priority: P3
milestone: next
area: Concurrency
tags: [concurrency, parallel, closures, diagnostics]
ids: [CONC023]
depends-on: []
---

# Call stored functions in a parallel loop

A `for parallel` refuses this program, which has no race:

```fa
type Reader = { read: () => Integer }

function call = (reader: Reader): Integer => reader.read()

function twice = (step: () => Integer): Integer => step() + step()

function visit = (): Integer => {
	mutable count = 0
	twice(() => {
		count += 1
		count
	})
}

mutable results = [1, 2, 3]
for parallel number in results { number = call({ read = () => 1 }) } -- error: CONC023
```

`reader.read()` calls a function that nothing names, so it counts as each function of the program with this type ([effects.rs](../../packages/lowering/src/ownership/loans/effects.rs)). One of them is the closure of `visit`, which changes a value that it captured: the loop is refused, although the program never calls `visit`. The larger a program is, the more of its stored functions meet a closure of the same type. The compiler written in Fa could not check the targets of a package at the same time for this reason: two functions `() => …` of the facts of the checker are enough.

The error has a second problem: it names neither the function nor the value that changes, so its reader has to guess which one of thousands it is.

## Candidate

A closure can only be called while the function that made it runs, when it borrows what it changes. For the closures of `visit` there are two cases:

- `visit` runs inside the round. Its `count` then belongs to this round, and no other one sees it.
- `visit` started before the loop and led to it. Only then do several rounds reach the same `count`.

So a captured change counts only when the function that made the closure can lead to the loop. An effect would hold the functions whose closures change what they captured, instead of one Boolean, and the check of the rounds would look for a path from each of them to the function of the loop. These paths follow the calls through values too, by type as today.

## Acceptance

- The program above runs, and the [refused programs](../../conformance/level-7/parallel/) stay refused, above all `given-functions-errors.fa` and `stored-functions-errors.fa`.
- A closure of a function that leads to the loop through a stored function is still refused.
- The error names the function and what it changes.
- `fa check` of the compiler written in Fa checks its targets at the same time.
