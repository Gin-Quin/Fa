# Resolved forms

The compile-time evaluator, JavaScript generator and LLVM backend must agree on what each expression does. Decisions they share belong in [analyzer lowering](../packages/analyzer/src/lower/). Storage, layout, destinations, inlining and other choices that only affect one target stay in that engine.

**Current coverage.** The shared modules cover parts of calls, comparisons, copies, indexing and `when`. Adoption varies by engine. The [contract list](../packages/analyzer/tests/engine-contract.txt) tracks the remaining direct reads. The full `Body::form(node)` interface below is the design target.

## 1. The contract

A form is a resolved view of one node of the existing tree. Children refer to nodes in that tree. A body supplies the analysis and substitutions of the current instance. Declarations remain available through the analysis. The [catalog](archive/2026-12-13/resolved-forms.md#1-the-forms-exact) describes the 50 proposed forms, their fields and the syntax that contributes to each.

### 1.1 Operands

Each use of a child records its type, destination conversion and consumption. A value is fresh, moved, copied or shared. The [analyzer determines moves](decisions.md#only-the-analyzer-decides-a-move). A reference records its owner, read or write access and whether the place may be absent. Preserve the lifetime through the last user, including a task returned by the call.

An engine can optimize how a value reaches a destination as long as it preserves evaluation, failure, aliasing and cleanup. An unresolved generic operation must be specialized before an engine needs its concrete answer.

### 1.2 Values

Resolve names to their bindings. Keep the written declaration for defaults and method lookup even when two declarations have the same shape. A closure records its captures and whether it can borrow them.

### 1.3 Constructors

Separate the order of evaluating initializers from the positions of fields in the result. Include the contributions of spreads and defaults. If construction stops, release the values already owned by the partial result.

### 1.4 Places and reads

For an assignment, [evaluate the target first](decisions.md#evaluate-the-target-before-the-value). Keep its base and indices available for the eventual store. A failed guard in an optional chain skips the entire guarded suffix, including argument evaluation. A loop transfers control to a specific target and supplies any result before leaving its scopes.

### 1.5 Operators

[Compare](../packages/analyzer/src/lower/compare.rs) records the first operand and ordered steps. In `a() < b() <= c()`, keep the value of `b()` for the second test. A false first test skips `c()`. Apply each comparison's own conversions. Test both the number of calls and their order.

### 1.6 Calls

Separate the operations that run from the places that consume their results. Evaluate a receiver and written arguments once in source order. Map their results to parameters afterwards. Keep omitted defaults, variadic elements and placeholders distinct. A default can depend on an earlier binding. At `start`, bind arguments and defaults before scheduling the body.

### 1.7 Control and scope exits

The [decision list](../packages/analyzer/src/lower/when.rs) evaluates the subject of `when` once. Apply tests in order and introduce bindings only for the selected arm. Use the same equality rules for a literal pattern as for the corresponding comparison.

Account for initialized values on every exit, including a failed operand, a throw, a labelled transfer and [cancellation](decisions.md#cancellation-unwinds-the-cancelled-tasks-scopes). Leave each scope once. A moved value has a new owner. A partially built aggregate still owes cleanup for its initialized parts.

## 2. Specialization

Retain a type-dependent operation until substitution resolves its domain, conversion and checks. A generic instance may choose an integer comparison where another requires text ordering. An engine that receives an unsupported operation must diagnose it explicitly. The [original contract](archive/2026-12-13/resolved-forms.md#2-the-questions-the-audit-left-open-settled) details substitution and lifetimes.

## 3. Built-in identity

The proposed generated enum identifies a registry entry. Keep facts such as effects, result types and callback behavior in the registry. Generate exhaustive owner and member matches so adding an entry exposes missing engine support. An unsupported operation needs an explicit refusal.

## 4. Families

| # | Family | Forms |
| --- | --- | --- |
| 1 | Operands: transfer and conversion at every sink | `Operand`, `Body` |
| 2 | Patterns and `when`: one list of tests, one equality | `When`, `Is`, `Destructure` |
| 3 | Optional chains | `Chain`, `Fallback` |
| 4 | Iteration and loop results | `For`, `Loop`, `While`, `Break`, `Continue` |
| 5 | Calls and the built-in enum | `Call`, `Compose`, `Convert`, `Copy`, `Builtin` |
| 6 | Assignment and places (with L0) | `Assign`, `Update`, `UpdateFields`, `Field`, `Index`, `Dereference`, `Borrow`, `PlaceRecipe` |
| 7 | Closures and captures | `Closure`, `FunctionValue` |
| 8 | Constants and compile-time branches | `Constant`, `Local`, `Global`, `Member`, `If` |
| 9 | Arithmetic and comparison | `Arithmetic`, `Compare`, `Equal`, `Logic`, `Not`, `IsIn` |
| 10 | Constructors, bindings and blocks | `Object`, `Tuple`, `Collection`, `Template`, `Range`, `Let`, `Block` |
| 11 | Errors, async, `destroy` | `Throw`, `Catch`, `Try`, `Return`, `Await`, `Start`, `Assert`, `Body::owed` |
| 12 | Reactivity and relations | `Watch`, `Reactive`, `WriteEffects` |

The table includes supporting records such as `Operand` and `PlaceRecipe`. Each batch can cover a subset of a family. Track adoption by the functions that read raw inputs, since several families may share a syntax view. The [migration matrix](archive/2026-12-13/resolved-forms.md#4-the-twelve-families-in-order) lists the original engine entry points and regression cases.

## 5. Checks

### 5.1 Direct reads

The engines deny `deprecated` and `unfulfilled_lint_expectations`. A function still reading marked syntax or analysis uses `#[expect(deprecated, reason = "raw: <slice>")]`. The [boundary tests](../packages/analyzer/tests/boundary.rs) exercise the compiler checks. Review wrappers too. A marked helper can return a Boolean that hides a raw decision from an unmarked caller.

The [contract test](../packages/analyzer/tests/engine_contract.rs) matches marks and listed functions in both directions. `FA_UPDATE_CONTRACT=1` can remove stale entries. Adding a reader requires a visible edit. Record all three engines together for each adopted subset, except for explicit transitions. An engine that has adopted it can keep no reader for that subset.

### 5.2 Dump

The [renderer](../packages/analyzer/src/lower/dump.rs) lists forms by node and prints fields in declaration order. Destructure fields exhaustively so adding a field requires updating the renderer. Compare [expected forms](../packages/analyzer/tests/forms.rs), observable output and refusal cases. Check JavaScript goldens and the [whole-program IR oracle](../scripts/ir-oracle.sh) when migrating existing behavior.

## 6. Review risks

A matching result alone can conceal a duplicated evaluation or a lost cleanup. Include a side effect in a reordered argument, a failing operand after a resource allocation and a branch that skips work. Compare refusals as well as output.

## 7. Adoption

### 7.1 Scope

Identify the forms and raw readers a change replaces. Cover the same subset in the three engines. Keep unsupported cases on their existing paths.

### 7.2 Evidence

Use a hand-written expected dump and an executable regression. Explain any changed generated code against the original behavior. Review the [family-specific questions](archive/2026-12-13/resolved-forms.md#11-open-to-be-designed-with-its-family) alongside the [language documentation](../documentation/README.md).

<a id="73-the-tasks-instruments-and-the-built-in-enum-first"></a>

### 7.3 First batches

F1–F4 introduced the boundary, list, oracle and renderer. F7–F9 migrated comparison chains together. See [F5](tasks/Expose%20the%20analysis%20dump%20and%20compare%20compiler%20runs.md), [F6](tasks/Generate%20the%20built-in%20identity%20enum.md) and [F10–F12](tasks/Evaluate%20direct%20calls%20in%20written%20order.md).

The first call batch covers synchronous direct calls with given arguments and an optional receiver. The [named-argument case](reviews/repros/design-resolved-forms/named-argument-order.test.fa) must produce 21. Check the dump, the compile-time result and both generated targets. Keep value callees, defaults, references, variadics and `start` on their existing paths until their own cases are covered.
