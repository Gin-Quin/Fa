# Contracts

A **contract** tells you what you must establish before a call, what the call may change and what you learn when it succeeds. Parameter types, ranges and effects already do part of this work. `where` and `ensures` let you describe relations between values.

:::tip
The compiler checks `where`, `ensures` and named predicates across files, on generic calls and through function values. It also checks guarantees about [changes to mutable values](#changes-to-mutable-values).
:::

## Extracting a check

Suppose you read a sample at a non-negative index. You want to check the index once even when the test and the access live in different functions.

```fa
predicate isPosition = (samples: Array<Integer>, i: Integer) =>
	i >= 0 and i < samples.length

function sampleAt = (samples: Array<Integer>, i: Integer): Integer
	where isPosition(samples, i)
=> samples[i]

function readSample = (samples: Array<Integer>, i: Integer): Integer? => {
	if not isPosition(samples, i) {
		return none
	}
	sampleAt(samples, i)
}
```

The test in `readSample` runs once. Reaching the call means the test succeeded. Inside `sampleAt`, the same fact proves that the access is safe. The compiler needs neither a second test nor a `try`.

If you replace the guard with `if i < 0 { return none }`, the call to `sampleAt` fails with `E-CONTRACT-1`. The lower bound is known. You still need `i < samples.length`.

The caller sees the contract of `sampleAt`. It can meet the condition with a loop, an earlier check, a literal or another function's guarantee. The caller never needs to see how `sampleAt` is implemented.

## Before a call

Each `where` is a **precondition**. The caller proves it and the body starts with it. An omitted argument is bound using its declared default, with all its effects, before this proof. A default itself cannot rely on the precondition. If the known facts about the default do not suffice, supply an explicit argument.

```fa
function first = (items: Array<Integer>): Integer
	where items.length > 0
=> items[0]

first([10, 20]) -- valid

function read = (items: Array<Integer>): Integer => {
	assert items.length > 0
	first(items) -- valid after the assertion
}
```

Without the assertion, `read` would fail to compile. It could also pass the obligation on by declaring the same `where`, or return `none` for an empty array.

A false precondition and one the compiler cannot prove are both compile errors. `try` cannot discharge a precondition. A plain array access still follows the [usual rules](/collections/arrays#smart-bound-checks), including negative indices and `IndexError` when the bounds are unknown. A function can choose a narrower domain, for example only indices from the start.

## After a call

Each `ensures` is a **postcondition**. The function proves it on every successful return. The caller learns it on that path. The special name `result` stands for the returned value.

```fa
function maximum = (a: Integer, b: Integer): Integer
	ensures result >= a
	ensures result >= b
	ensures result == a or result == b
=> if a < b { b } else { a }

function count = (input: Integer): (Integer where self >= 0) => maximum(0, input)
```

The first two clauses give lower bounds. The last rules out returning a third, larger value. Swapping the two branches violates the contract even though both branches still return an `Integer`.

A function returning nothing can guarantee something about an argument. This is useful for validation at the edge of a program.

```fa
type InputError = Errors { Missing }

function checkPresent = (value: Integer?) throws InputError
	ensures value is not none
=> {
	if value is none {
		throw InputError.Missing
	}
}

function readValue = (value: Integer?): Integer throws InputError => {
	try checkPresent(value)
	value -- Integer
}
```

On the error path, `value` may still be `none`. A `catch` that continues joins the two paths and loses the guarantee. A `catch` that returns leaves it intact on the remaining path.

Postconditions apply to explicit returns, the final expression and a block that completes without a value. They give no guarantee of termination or freedom from errors or [stops](/values/errors#stops).

## Predicates

A `predicate` names a condition. It returns a `Boolean`. A direct test gives exactly the [narrowing](/control-flow/conditionals#narrowing) of its definition, on **both** branches.

```fa
predicate isMissing = (value: Integer?) => value is none

function orZero = (value: Integer?): Integer => {
	let missing = isMissing(value)
	if missing {
		return 0
	}
	value
}
```

A local `let` initialized with any condition in the [contract language](#writing-a-contract) keeps this connection. Writing `let missing = value is none` or `let present = not isMissing(value)` works just as well. If a dependency changes, the Boolean keeps its value and loses the connection. A test with an effectful argument can still run but cannot be saved as a proof.

Writing through a parameter also ends a proof about the modified field.

```fa
type Box = { value: Integer? }
predicate isMissing = (value: Integer?) => value is none

function clear = (box: Box) mutates box.value => {
	box.value = none
}

function example = (box: Box) mutates box.value => {
	let missing = isMissing(box.value)
	clear(box)
	if not missing {
		let n: Integer = box.value -- error: E-OPT-1 after the write
	}
}
```

A predicate has typed, named parameters and a single condition as its body. Its result type is always `Boolean`. It has no effects, variadic parameters, captures or recursion, including indirect recursion. It can use other predicates. Any default argument must obey the same rules as the condition. Its definition is part of its signature.

Declare a predicate in a file, in a namespace or inside a block. It follows the visibility rules for functions. Use a free predicate for a method's receiver.

A file named `isPosition.fa` can [export](/architecture/modules#export-forms) a generic predicate. The caller can infer `Item` from the array or supply it explicitly.

```fa
export predicate = <Item>(items: Array<Item>, i: Integer) =>
	i >= 0 and i < items.length
```

A neighboring file can select the predicate through [`folder`](/architecture/modules#import-rules) and use it in its own signature.

```fa
use isPosition = folder.isPosition

function at = (items: Array<String>, index: Integer): String
	where isPosition(items, index)
=> items[index]

console.log(at(["red", "green"], 1)) -- green
```

In executable code, a predicate is an ordinary call. Arguments are evaluated once, even when the condition mentions one twice. In a clause, the predicate only describes a fact and generates no call. A regular function returning `Boolean` exposes only its signature. Changing its implementation cannot silently change what callers can prove.

## Changes to mutable values

`mutates` says what can change. In an `ensures`, use `old(path)` for the value on entry and `new(path)` for the value at successful exit.

```fa
type Stock = {
	available: Integer where self >= 0
	reserved: Integer where self >= 0
}

function takeOne = (stock: Stock) mutates stock.available
	where stock.available > 0
	ensures new(stock.available) == old(stock.available) - 1
=> {
	stock.available -= 1
}

mutable stock = Stock { available = 3, reserved = 2 }
takeOne(stock)
let remaining: Integer where self == 2 = stock.available
```

The call preserves facts about `reserved` because its effect covers only `available`. The caller learns the new count from the postcondition. The compiler never copies the stock or saves a counter at runtime for a clause.

- In `where`, write the entry path directly. In `ensures`, a path the signature allows the function to change **must** say `old` or `new`. Every other path is written directly.
- Both forms require an observation the function's effects can change. Use the same paths, possible overlaps and implied writes as [reference checking](/advanced/reference-checking#places-and-paths). For example, when `target: Node in nodes`, a write to `nodes[..].value` can change `target.value`. A wider `mutates stock` covers its writable fields. A method allowed to change a `readonly` field can describe that change. A caller's `mutable` declaration alone gives no such permission.
- An item write preserves `items.length`. An effect allowing removal, such as the invalidation by `pop`, includes a possible change to the collection's count. The count survives as a readable path even when an element disappears.
- The argument is one path with a scalar value, a presence or a union tag. It must be readable at the indicated point. Neither form accepts a whole collection, a computation, `result`, an invalidated place or a nested `old` or `new`. Test an optional or a union directly with `is` on the corresponding form.
- Entry follows argument binding, including defaults. If a default increments a counter from 3 to 4, `old(counter.value)` denotes 4. A guarantee that the body leaves it unchanged preserves 4. Exit follows the effects of evaluating the return value and leaving the scope. There is one entry state per call, even if the body writes the field several times.

A postcondition can establish a new **value** fact. It can never make an invalidated **reference** valid again.

## Writing a contract

The existing [effects](/functions/defining-functions#defining-functions) keep their order. Write zero or more `where` clauses, then zero or more `ensures` clauses, after the effects and before `=>`. Each clause takes one condition. Clauses of the same kind are joined by `and` in written order. Like `throws`, `where` and `ensures` are reserved words. They continue a signature across a newline. A clause ends at the next clause, the body arrow or the end of the function type.

```fa
function at = (items: Array<Integer>, i: Integer): Integer
	where i >= 0
	where i < items.length
=> items[i]
```

`requires` still asks the environment for a value. `where` asks the caller for a fact. The two can coexist.

### Signatures

A synchronous Fa function, method or lambda can declare clauses. A function declaring `ensures` writes its effects even for an expression body. A lambda can receive them from its expected type.

A function type writes clauses after the result type and effects, for example `(n: Integer) => Integer where n >= 0 ensures result >= n`. Name every parameter used by a clause. A clause after the arrow is allowed only on a function type. Parenthesize a nested function type to attach clauses to it. This also protects a comparison inside [angle brackets](/types/generics#angle-brackets-and-comparisons), as in `Array<((n: Integer) => Integer where n > 0)>`.

`result` exists only in `ensures` of a function returning a value. Declare that return type explicitly. A parameter named `result` must be renamed to use `ensures`. Local variables in the body remain free to use the name.

Asynchronous functions, foreign declarations and the implicitly invoked `destroy` method keep their existing effects and take no clauses in this version. An entry point invoked from outside Fa cannot declare a precondition. A Fa wrapper can validate an external input or result before promising a fact about it.

### Conditions

The compiler accepts integer and Boolean parameters, integer type bounds, array and string lengths, set and map sizes, optional presence tests, direct predicate calls and their combinations. A clause or predicate can also follow public data fields on an object parameter, including `self`. It can read an integer, a Boolean, a length or a size this way.

```fa
type Counter = {
	n: Integer
	function positive = (self): Integer
		where self.n > 0
		ensures result == self.n
	=> self.n
}

function read = (counter: Counter): Integer =>
	if counter.n > 0 { counter.positive() } else { 0 }

console.log(read({ n = 5 })) -- 5
```

The table gives the full language rules. Paths through optional or union fields and fields of `result` remain planned.

| Part | Allowed in a clause or predicate |
| --- | --- |
| Names | Named parameters including `self`, visible scalar `static` constants, also as a field like `limits.maximum`, and integer type bounds such as `Integer.maxValue` |
| Observations | Visible data fields, `length`, `size`, and in postconditions the result and the two forms for mutable paths |
| Tests | Boolean values, integer comparisons and chains, equality with literals, `is` and `is not` with literal, type or union member patterns, `is in` and `is not in` with literal ranges |
| Combinations | Parentheses, `not`, `and`, `or`, direct predicate calls and one constant offset per integer term |

Every read must be valid when reached, using short-circuit evaluation. A clause can use an earlier condition to make a field accessible. A predicate must be valid for its declared parameter types alone. Check which observations need `old` or `new` after substituting predicate arguments. If a predicate reads a changing field, pass that field explicitly, as in `isPositive(new(stock.available))`.

A clause cannot read environment requirements, captures, module variables, a consumed argument at exit or private state hidden from the caller. The condition language excludes indexing, general calls, writes, shared synchronization state, reactive reads, relation traversal, floating-point arithmetic and any operation that could fail or stop. Clauses never evaluate an argument again or create a borrow, move, reactive subscription or runtime check.

A saved Boolean test in executable code can additionally name local places. Only observations the checker can still identify contribute facts.

### Integer offsets

In a clause, an offset is a mathematical integer expression. For example, `where i + 1 < items.length` describes a bound even for the largest `Integer`. It generates no addition. A value passed **to a predicate** in a clause must still fit its parameter type.

In executable code, including a predicate definition, the ordinary [arithmetic rules](/values/numbers#overflow) apply. A predicate must prove that every operation is exact before using its result. For an unrestricted `i: Integer`, `i >= 0 and i + 1 < items.length` fails that test. Use the equivalent safe comparison.

```fa
predicate hasNext = (items: Array<Integer>, i: Integer) =>
	i >= 0 and i < items.length - 1
```

A length is non-negative, so subtracting one fits. On the true branch, the bound now proves that computing `i + 1` is exact and the next item exists.

## What the compiler proves

The rules are fixed across compilers. They combine [range analysis](/values/numbers#range-analysis), [narrowing](/control-flow/conditionals#narrowing) and the [paths of effects](/advanced/reference-checking#places-and-paths).

### Conditions and branches

Learn a condition as on the corresponding branch of an `if`. Substitute the evaluated arguments of a predicate into its condition. For `and` on the true path, learn both tests. For `or` on the false path, learn both negations. For the other paths, join the possible short-circuit outcomes. `not` exchanges the paths.

Keep the test itself while its dependencies are unchanged. This allows forwarding the same condition even when joining its alternatives loses precision. Two tests match when they have the same operators, constants and observations after expanding predicates and removing grouping parentheses.

Prove a condition from a known test, its narrowing or the integer rules below. Prove a conjunction in order. Prove a disjunction if the left side holds or the right side holds under the negation of the left. Check a return through a final `if` or `when` separately in each reachable arm before joining.

### Comparisons

Keep integer bounds of the form `a - b <= k` for current values and a constant `k`. A bound on one value uses zero as the other. Move constant offsets to the right, turn `a < b` into `a - b <= -1`, reverse `>` and `>=`, and take equality in both directions. Add bounds along a chain and use the tightest bound. This proves `i < n` from `i <= n - 1`. A chain proving that a value is less than itself makes the path unreachable.

Record an equality for a copy or an exact offset. If an operation can wrap or lose precision, discard the mathematical result interval too. In particular the interval left after a development overflow check cannot prove a clause or justify removing another safety check. A contract must hold with [overflow checks](/architecture/configuration) on and off for the chosen target.

### Calls and writes

1. Match parameters to the values actually passed. Check types, effects and aliasing as usual. Prove each precondition after binding and before entering the body.
2. Apply all possible writes and invalidations on both success and failure. On success only, learn the declared postconditions with `result` bound to the returned value.
3. Apply a fact about an evaluated value to the caller's place only if it still denotes that value.

Forget a fact when a write through any alias can change an observation it depends on. Replacing a prefix changes its children. Writing an item preserves the length. Changing the length forgets relations to the old length. A test of presence survives an update inside the present member. The same rules apply to saved tests, callbacks and [suspension](/control-flow/conditionals#when-narrowing-ends).

The body starts with the declared types and preconditions. Local facts cross a call through these clauses, predicates, result types and effects. A stronger fact known at one call site never becomes an assumption at all the others.

### Joins and loops

At a join keep facts common to the reachable paths and the union of possible members. For each pair of integer observations take the larger of the tightest bounds on the incoming paths. An absent bound is infinite. Thus `a < b` joined with `a <= b` gives `a <= b`.

At a loop header start with the entry state and join the back edges, including `continue`. Drop a bound as soon as it grows, keeping the limits guaranteed by the type. Apply this to differences as well as intervals. Use chains of retained bounds to answer queries. A dropped bound stays out of subsequent widening rounds at that header. Repeat until stable. Join `break` paths at the exit.

## Passing functions

A function value keeps the obligations and guarantees of its visible type. The names in the function type can differ from those in the original declaration.

```fa
type Reader = (items: Array<Integer>, i: Integer) => Integer
	where i >= 0
	where i < items.length

function read = (data: Array<Integer>, index: Integer): Integer
	where index >= 0
	where index < data.length
=> data[index]

let readAt: Reader = read
console.log(readAt([4, 5], 1)) -- 5
```

Storing `read` in `(Array<Integer>, Integer) => Integer` fails with `E-CONTRACT-1`. That type would allow a caller to pass any index. After the ordinary [compatibility checks](/functions/defining-functions#function-types), the compiler checks a function `f` against a type `T` like a wrapper with the signature of `T` that calls `f`.

1. Start with `T`'s parameter types and preconditions. Match arguments by position. Prove `f`'s preconditions.
2. Apply `f`'s effects. On success, learn its result type and guarantees, keeping facts about unchanged places.
3. Prove `T`'s guarantees on the result visible through `T`. Only the published contract of `f` is available. An identical guarantee on the same observations can always be forwarded, even when joining its alternatives would lose precision.

For example, `(n: Integer where self >= 0) => Integer` can accept a function taking `Integer` with `where n >= 0`. Its callers already supply the proof.

Inferred function values and aliases keep the clauses. An explicit type can forget guarantees. A predicate passed as an ordinary Boolean function loses its connection to the tested places. A lambda checked against a function type starts with its required conditions and must prove its guarantees.

For a call with several possible implementations, meet the preconditions of every possible target. Keep only common guarantees and apply the union of effects. A generic body is checked against its declared constraints.

### Adapting a function

Binding `floor` to `1` leaves the caller responsible for `n >= 1`. The guarantee then supplies the proof for the second step.

```fa
function atLeast = (n: Integer, floor: Integer): Integer
	where n >= floor
	ensures result >= floor
=> n

function positive = atLeast with (floor = 1)
function needsOne = (n: Integer): Integer where n >= 1 => n
function checked = positive then needsOne
console.log(checked(4)) -- 4
```

- A [composition](/functions/function-composition) keeps the first step's preconditions. Check every later step at composition time using the preceding result type and guarantees, just as in a wrapper. Reject a step whose preconditions cannot be proved. Export the last step's guarantees that refer only to its result. Check a slice again as a fresh composition.
- With [partial application](/functions/defining-functions#partial-application-with-with), substitute bound literals in the clauses. Discharge a precondition on bound arguments alone at binding time. Keep conditions on remaining parameters. Drop guarantees that would need a hidden capture. Reject any remaining precondition that needs such a capture. A wrapper can perform the check at call time.
- An adapter can forget guarantees. It must still prove every precondition from its own inputs. The same rule applies to asynchronous callbacks and will apply to foreign function pointers.

:::implementation
## Implementation details

[Contract observations](../../packages/checker/src/contracts/moments.rs) distinguish entry facts from observations at a successful return. A call freezes the entry facts after evaluating written arguments and [defaults](../../conformance/level-3/contracts/default.fa). The checker applies the writes on both exits and adds `ensures` only on success. See the [walkthrough](../../design/contracts.md#a-mutation-step-by-step) and [conformance programs](../../conformance/level-3/contracts/).
:::
