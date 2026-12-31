---
status: backlog
priority: P4
milestone: next
area: Concurrency
tags: [concurrency, parallel, closures, diagnostics]
ids: [CONC023]
depends-on: []
---

# Change an array while stored functions read their captures

A `for parallel` refuses this program, which has no race:

```fa
type Reader = { read: () => Integer }

function call = (reader: Reader): Integer => reader.read()

function twice = (step: () => Integer): Integer => step() + step()

function look = (names: Array<String>): Integer => {
	mutable lengths = [0]
	lengths.push(names.length)
	twice(() => lengths.length)
}

mutable results = [1, 2, 3]
for parallel number in results { number = call({ read = () => 1 }) } -- error: CONC023
```

`reader.read()` calls a function that nothing names, so it counts as each function of the program with these parameters ([effects.rs](../../packages/lowering/src/ownership/loans/effects.rs)). One of them is the closure of `look`, which reads a place that it captured. The compiler does not know which place, and the rounds change `results`: it refuses the loop, although `look` captures its own array and the program never calls it. The larger a program is, the more of its stored functions meet a closure with the same parameters.

`std.parallel.map` is the way around it: its rounds only change the list of the results, which no closure can read. The error does not help to find it. It says that the function changes a value outside, while it reads one, and names neither the function nor the value.

## Candidate

A closure that borrows a place can only be called while the function that made it runs. For the closure of `look` there are two cases:

- `look` runs inside the round. Its `lengths` then belongs to this round, and no other one changes it.
- `look` started before the loop and led to it. Only then can its place be `results`.

So a captured read counts only when the function that made the closure can lead to the loop. An effect would hold the functions whose closures read or change what they captured, instead of two Booleans, and the check of the rounds would look for a path from each of them to the function of the loop. These paths follow the calls through values too, by parameters as today.

## Acceptance

- The program above runs, and the [refused programs](../../conformance/level-7/parallel/) stay refused, above all `given-functions-errors.fa` and `stored-functions-errors.fa`.
- A closure of a function that leads to the loop through a stored function is still refused.
- The error says whether the function reads or changes, and names the function and the value.
