# Contracts in Fa

**Contracts across files and function values · 22 December 2026**

The [language specification](../documentation/functions/contracts.md) defines the rules. The [checker design](checker.md#6-facts-and-contracts) gives the implemented representation and algorithms. This page follows a proof through the [compiler](compiler-architecture.md) and records how later levels extend it.

| Level | Scope |
| --- | --- |
| 1 · Implemented | Direct calls, named predicates and their defaults, `where`, `ensures`, optional presence, integer bounds, array and string lengths |
| 2 · Implemented | Exported, local and generic predicates, clauses on methods and function types, lambdas, compositions and partial applications |
| 3 · Planned | Effects, aliasing, mutable paths and their `old` and `new` observations |

## Decision

Let the checker answer the same question at a branch, a call and a return. **Which facts hold about these values here?** Give a function one contract containing its types, effects, entry conditions and successful return guarantees. Keep the facts local to one body and publish the contract.

Three choices determine the rest of the design.

1. An ordinary function exposes its declared relations. A `predicate` exposes its condition. A caller never depends on a clever analysis of another function's private implementation.
2. Effects say which previous facts can survive a call. A guarantee supplies facts about the resulting state. The rules for invalidating references still have the final word on whether a place exists.
3. Everything needed to prove a clause belongs in `fa-checker`. Lowering receives the same kinds of decisions it already receives for overflow. Engines gain no contract machinery.

Extract the condition from an `if` and the access from its branch. The [lowered example](../packages/lowering/tests/programs/position.ir) contains one predicate call and a plain load. The [three-file program](../conformance/modules/level-2/predicate/) uses the same proof at the call and in the body.

## One example through the pipeline

```fa
predicate isPosition = (items: Array<Integer>, i: Integer) =>
	i >= 0 and i < items.length

function read = (items: Array<Integer>, i: Integer): Integer
	where isPosition(items, i)
=> items[i]

function get = (values: Array<Integer>, index: Integer): Integer? => {
	if not isPosition(values, index) {
		return none
	}
	read(values, index)
}
```

| Point | What the checker knows | What runs |
| --- | --- | --- |
| Enter `get` | `index` has the range of `Integer` | Nothing additional |
| Test the predicate | Both outcomes have the refinements of the condition | One Boolean call |
| Continue past the return | `0 <= index < values.length` | The successful branch |
| Bind `read` | Substitute the two actuals in its precondition and prove both comparisons | One call to `read` |
| Check `read` independently | Assume `0 <= i < items.length` at entry | A plain indexed load |

Replace `predicate` with `function` and the last call in `get` fails to check. The Boolean still has the same runtime value. Its type alone says nothing about either argument. This distinction makes a change to the body of an ordinary function a private edit.

`predicate` names a condition. A guard is one use of it, as are an assertion and a precondition. The false branch matters just as much as the true one. For example, after `if isMissing(x) { return }`, an optional `x` is present. A one-way guarantee such as “true implies present” cannot justify reasoning in the other direction.

## What crosses a boundary

Levels 1 and 2 check parameter and result types, `throws`, `where` and `ensures`. The rows for requirements, mutations and invalidations describe later work.

| Part of the contract | Checked at the call | Checked in the body |
| --- | --- | --- |
| Parameter types and `where` | Supply compatible values and establish each fact | Start with those types and facts |
| `requires` | Resolve the environment | Use the declared dependencies |
| `mutates`, `invalidates` | Apply possible changes on **every** exit | Cover the actual changes and respect aliasing |
| `throws` | Handle or propagate errors | Account for escaping errors |
| Result type and `ensures` | Learn them on **success** | Prove them on every successful exit |

A ranged result supplies a guarantee about one value. A guard on an optional establishes a local fact about its tag. At level 2, a method can require a bound on an ordinary [argument](../conformance/level-2/methods/receiver.fa) or on a [public field of `self`](../conformance/level-2/contract-fields.fa). A clause or predicate can follow public data fields of an object parameter to an integer, a Boolean, an array or string length or a set or map size. Private fields, paths through optional or union fields and fields of `result` stay outside this subset.

The checker [publishes a condition](../packages/checker/src/contracts/fields.rs) with the tracked parameters first, including the slot for `Float`. Next come the observed fields, then the tracked result. Each path names a parameter position and a sequence of field names. This preserves the meaning of a contract when [a function adapter reorders fields](../conformance/level-2/contract-field-values.fa). The checker reads guarantees in a copy of the signature's facts. The body still has to prove them on every successful return.

A call uses each argument's field identities [when that argument is evaluated](../conformance/level-2/contract-field-order.fa). A write in a later argument replaces the affected identities in the caller. A guarantee about the earlier value still refers to the original identities. These observations add no runtime reads.

[Functions in other files](../conformance/modules/level-2/contract/) share the checked signatures of one program. A predicate call in a clause resolves in the declaration's scope, including a [namespace](../conformance/modules/level-2/namespaced-contract/). A [generic predicate](../conformance/modules/level-2/generic-predicate/) uses its selected type arguments. The condition refers to the slots of the signature, so substituting the caller's observations works across parameter renamings.

**Function values.** The checker [tests a conversion](../packages/checker/src/functions/values.rs) in a fresh body. Start with the target parameter types and preconditions. Check a call to the source with those arguments, then prove the target guarantees from the result and the facts that hold on success. A [narrower parameter type](../conformance/level-2/function-adapters.fa) can supply a missing proof. The checker can change the visible clauses alone without adding a call. A change of parameter, result or error types can require a generated adapter.

- A [stored function](../conformance/level-2/stored-contract.fa) uses its visible contract. A lambda checked against that type starts with its preconditions and proves its guarantees. A predicate stored as a Boolean function loses the refinement of its definition.
- A [composition](../conformance/level-2/composition.fa) assumes the first preconditions and checks each subsequent call using the previous result. Only final guarantees independent of the intermediate argument survive. Slicing checks the selected steps again.
- A [partial application](../conformance/level-2/partial-application.fa) substitutes bound literals, proves clauses on bound inputs and renumbers the remaining parameters. It drops a guarantee that needs a hidden capture and rejects an outstanding precondition that needs one.

The distinction between an obligation and a check is deliberate.

| Question | Proved | Disproved | Unknown |
| --- | --- | --- | --- |
| Explicit `where` or `ensures` | Accept | Compilation error | Compilation error |
| Built-in index is valid | Plain access | Compilation error | Existing `IndexError` path |
| Integer operation fits | Plain arithmetic | Compilation error | Existing overflow policy |
| Reference remains valid | Allow use | Compilation error | Compilation error |

An explicit `assert` remains executable in all builds. Reaching the statement after it establishes the condition. Turning every unknown precondition into a runtime assertion would silently add stops and make the cost of a refactoring hard to predict. Giving array access a mandatory user `where` would break ordinary `try items[i]`. Keep the existing behavior of both.

## One flow of facts

### Identity comes before logic

Local flow tracks [field paths and tuple positions](checker.md#518-types-and-objects), lengths and union alternatives within a body. The table also gives the intended rules for references, effects and suspension.

Use the [reference checker's paths and alias rules](../documentation/advanced/reference-checking.md#places-and-paths). A path identifies storage. A fact is about an observation of that storage at a particular point. For instance, the presence of `order.lines`, its length and its first element can change independently.

Give each observation a current value identity within the body. An assignment changes the identity at the destination and affected projections. Other names of the same place see the change. A scalar already loaded into a separate local keeps its own value. A `use` alias follows the place. A `reuse` changes the alias's target. Keep the [existing distinction](../documentation/advanced/reference-checking.md#may-designate) between possible overlap, used when forgetting facts, and a single known target, needed to grant a fact to a particular owner.

| Event | Preserve | Forget or recompute |
| --- | --- | --- |
| Write `items[i]` | Length, unrelated fields | Old item facts and affected descendants |
| Replace `order.lines` | Facts about `order.id` | Old presence, length and contents of `lines` |
| Push into present `order.lines` | Presence | Previous length relations and references affected by movement |
| Write via an alias | Facts disjoint from all targets | Dependencies overlapping any possible write |
| Suspend | Stable local facts | Facts exposed to intervening writes under the task rules |

Compute the affected observations once, including implied effects. For example, `pop` can change the length even though its invalidation path names only the old last element. Resolve that path before updating the length. Reference validity still follows the owning edges and precise invalidation path. Forgetting the old length must never invalidate a surviving reference to the first element by itself.

A local `let` saving a condition in the contract language records the dependencies of its test, whether written inline or as a predicate. Drop its connection on the first possible change to any of them, including through a callback. Reaching the old numeric length again does not restore an expired connection. The reference checker also never revalidates an old alias on the strength of a new equality.

A [nonescaping function](../conformance/level-2/borrowed-callbacks.fa) can read a changed local at the call. For instance, a function reading `items[i]` cannot assume `i = 0` from the declaration if the caller might assign `i = 100` before invoking it. An [escaping closure](../conformance/level-2/closures.fa) has its own immutable snapshots. With future write effects, a borrowing closure will need facts stable across all invocations, including earlier callbacks and writes before a lazy iterator runs.

### A small proof procedure

Represent each bound `x - y <= k` by an edge from `y` to `x` of weight `k`. Zero is a distinguished vertex for intervals. Strict comparison contributes −1, equality contributes two bounds. A shortest path gives the tightest bound. A negative cycle makes the path unreachable. Use exact weights even for a difference between two extreme machine values. Keep excluded literals, possible union members and reference validity in their existing domains.

For example, the guard `i < n` establishes `i - n <= -1`. With the upper bound of `n` this proves that `i + 1` fits an `Integer`. Assigning `j = i + 1` adds `j - i <= 1` and its converse. Chaining gives `j - n <= 0`, exactly what a callee asking for `j <= n` needs.

Use four operations with the same meaning for source conditions and signature conditions.

- **Learn** the true or false outcome using the existing short-circuit branch rules.
- **Prove** a condition from current facts without changing the incoming state. Temporary assumptions for the right side of `and` or `or` are scoped to that proof.
- **Forget** observations a write, invalidation or intervening task may change, including implicit effects.
- **Join** reachable predecessors. After matching observations, take the pointwise maximum of the tightest incoming bounds, using infinity for absence. Thus `a < b` and `a <= b` join to `a <= b`. Union the possible members and keep a saved test only when it describes the same unchanged observations on every incoming path.

Join a loop's entry with all back edges including `continue`. Reuse one identity per loop header and place. Widen by removing each entry bound that weakens on any back edge after renaming. Preserve the type limits. Keep removed pairs out of subsequent widening rounds even if another path still proves a bound. The set of candidate pairs can only shrink. Never accumulate one historical value per iteration. A `break` contributes to the loop exit. Issue diagnostics and mark checks from the stable state.

The graph describes mathematical offsets in erased clauses. Executable offsets, including those in predicates, must be proved exact before they can supply a mathematical relation. In particular, keep the interval used to decide whether to emit an overflow stop separate from the facts safe to publish. For `n: Integer where self >= 0`, a body returning `n + 1` cannot guarantee `result >= 1` from the interval after a development stop. The largest input wraps on an unchecked native build. Adding `where n < Integer.maxValue` makes the proof valid. The same restriction applies to removing an index check.

The closed graph defines the intended answer. The checker [stores sparse edges](checker.md#69-storage-and-cost) per body and searches on demand. A copy with an exact offset can reuse the same value identity. Joins can lose an unstated relation. For example, two locals both assigned `1` on one branch and `2` on the other retain the interval but can lose their equality. The storage measurements and this difference from the full rule are recorded in the checker design.

### A call in evaluation order

The checker follows this sequence, with the [effects and observations](checker.md#contracts-over-changes) of level 3.

1. Evaluate receiver, arguments and defaults in Fa order. Record evaluated values and borrowed places. For a loaded scalar, a later argument writing its source cannot change what was passed. For a borrower, respect the lifetime and read rules of [evaluated operands](../documentation/advanced/reference-checking.md#evaluated-before-used-after).
2. At body entry, use the final binding, check preconditions and resolve effect paths. Record the entry observations mentioned by `old`. If binding fails, only effects already incurred apply. There is no body exit.
3. Apply the full set of possible body effects to both continuations. Include callbacks, captures, requirements and implied relation writes. On failure propagate this state without guarantees.
4. On success bind the result, resolve `new` against the exit state and learn guarantees. Project facts back to the caller only for still-identifiable observations. Discard temporary entry identities after retaining consequences for live values.

An omitted argument runs its default before `old` is bound. Publish the binding order, effect paths and facts supplied by each default with its declaration, including across module boundaries. A default given by a private call exposes the call's summary. If it can increment a field from 3 to 4, a body promising `new(field) == old(field)` cannot return the caller to 3 by assumption. With an exact increment summary it preserves 4. With only a write effect the value stays unknown. Passing that argument explicitly skips its default.

**Inside the function**, check each successful return against the original entry observations. Split a returned conditional into its arms before checking the guarantee. Check each arm after evaluating its return expression and accounting for exit effects. Never assume a guarantee in order to prove itself. A recursive call uses the declared contract after proving its own preconditions. This is partial correctness. A diverging recursive call supplies no successful execution.

### A mutation, step by step

This [conformance program](../conformance/level-3/contracts/stock.fa) uses the effect and reference checks of level 3.

```fa
function takeOne = (stock: Stock) mutates stock.available
	where stock.available > 0
	ensures new(stock.available) == old(stock.available) - 1
=> {
	stock.available -= 1
}
```

For the [stock example](../documentation/functions/contracts.md#changes-to-mutable-values), call the entry count `a`. Its type and precondition imply `1 <= a`. Subtracting one is exact. The assignment produces `b = a - 1`. Returning now proves the guarantee. Subtracting twice would require proving the second operation safe and would fail to prove the stated change.

At a call with three items available, retain `a = 3`, forget the previous count at the writable path, then use `b = a - 1` to learn `b = 2`. The caller needs neither a copy of the object nor a runtime log of writes. A throw after a change would leave the count unknown within its type. There is no implicit rollback.

Requiring both `old` and `new` on changeable observations makes a review mechanical. An unmarked operand must be stable. Enlarging `mutates` to cover such an operand forces the author to choose the intended state. An effect on a collection element alone cannot authorize `old(items.length)`.

## Fit with the existing crates

| Component | Change |
| --- | --- |
| `fa-parser`, `fa-formatter` | Recognize the contextual declaration and clause boundaries. Reuse expression syntax and source spans. Preserve clause order, comments and multiline signatures. |
| [Signature collection](../packages/checker/src/functions.rs) | Resolve clause names to parameter positions and projections. Validate conditions and the acyclic predicate definitions before ordinary bodies use them. An explicit `ensures` requires explicit effects and a written type for any named result. Resolve possible overlaps and implied writes before classifying a path as stable. |
| [Expression checking](../packages/checker/src/expressions.rs) and [intervals](../packages/checker/src/intervals.rs) | Keep the existing interval operations. A body owns its flow state. Blocks, early exits and calls transform that state. Return diagnostics point back to the declaration. |
| [Checked program](../packages/checker/src/checked.rs) | Record what operations need a check, following `Overflow`. Keep calls to executable predicates as ordinary Boolean calls. Erase specification-only expressions. |
| [Lowering](lowering.md), IR and engines | Lower checked operations once in source order. No predicate expansion at runtime, contract instruction, snapshot, additional argument or new engine dependency. |

A separate package interface will need typed conditions over parameter positions, visible fields, entry and exit observations and the result. Include the definitions of predicates referenced by that interface, transitively. A predicate edit can change the meaning of unchanged clause text. Track the interface, target and arithmetic policy at the [stages that use them](incremental-compilation.md#processing-a-revision).

## Integration and acceptance

The [level 1 tests](tasks/Implement%20language%20level%201.md) cover the single-file examples. Level 2 adds [multi-file programs](../conformance/modules/level-2/) and [checker refusals](../packages/checker/tests/cases/function_values/contracts.fa). Level 3 adds [changes through references](../conformance/level-3/contracts/) and [their refusals](../packages/checker/tests/cases/contracts/mutation.fa).

| Earliest dependency | Acceptance test |
| --- | --- |
| Level 1, flow facts and assertions | Local guards, early exits, joins, loop widening and overwritten operands give the existing answers. |
| Level 1, named `predicate`, `where` and `ensures` | `maximum` proves three clauses. Swap its arms and reject the offending return. A forward call gives the same answer. |
| Level 1, optionals and errors | The validator narrows after `try`. A continuing handler loses the guarantee. One bad early return is enough to reject the definition. |
| Level 1, arrays | The opening example has one executable predicate call and a plain access. A missing guard fails at the caller. An uncontracted access still throws. |
| Level 2, `export predicate`, generics, methods, function types and adapters | Move the definitions across files, rename parameters and test both directions of compatibility. A stronger hidden precondition fails. |
| Level 3, effects, references, `old` and `new` | `takeOne` exports the new count. Test a sibling write, an alias, an invalidated reference, an error after a write and an ineligible `old`. |
| Later levels | Suspension and callbacks discard unstable dependencies. Validate data at foreign boundaries before exporting a guarantee. |

The [checker cases](../packages/checker/tests/cases/contracts/) check diagnostic codes, [lowering examples](../packages/lowering/tests/programs/) show which operations remain and [conformance programs](../conformance/README.md) run on every active engine.

The interpreter checks arithmetic promises and the bounds of plain indexed loads. A broken promise is an internal error. Executable assertions in conformance programs can check examples of postconditions without making the interpreter evaluate clause syntax.

For the [missing upper bound case](../packages/checker/tests/program.rs), replace the guard in `get` with `if index < 0 { return none }`. The checked lower bound alone cannot prove the predicate. The checker points to `read(values, index)` and issues `E-CONTRACT-1`.

```text
This call does not prove `where isPosition(items, i)`, which `read` asks for. Check `index < values.length` before this call
```

A contradiction gets a distinct diagnostic saying the clause is always false here. Keep this distinction when adding notes on invalidating writes.

## Scope of the decision

[Rattle's contracts](https://github.com/anthropics/rattle/blob/main/rattle/docs/REFERENCE.md#contracts) separate caller obligations, return guarantees and termination. Fa can adopt that separation with a much smaller proof language. A stronger solver changing which programs compile would break the promise of fixed rules. Keep user-defined type invariants, loop annotations, quantified collection properties, termination proofs and a separate `prove` statement outside this first decision.

One test of that boundary is `filter`. A relation between input and output lengths fits this design. Proving that every output item satisfies an arbitrary callback requires a richer specification. Even a verified length contract cannot establish that the right items were kept.
