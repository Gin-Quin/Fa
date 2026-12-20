# Checker

The checker reads the syntax tree once. It resolves every name, gives every expression its type and reports what is wrong. Its result is the **checked program** ([`checked.rs`](../packages/checker/src/checked.rs)): the only thing the [lowering](compiler-architecture.md#pipeline) reads.

The crate is `fa-checker` (`packages/checker`). The language is specified in [`documentation/`](../documentation/README.md): this page only says which part of it each level accepts, and what the documentation leaves open.

## 1. The checked program

1. **One shape per meaning.** `a += 1` is an assignment of `a + 1`. `a == b` is a chain of one comparison. A group `(a)` disappears. The lowering never sees two forms of the same thing.
2. **Every name is an identifier.** A use of a value holds a `LocalId`, a call holds a `FunctionId` or a built-in. No later stage looks a name up.
3. **Every expression has its type**, and every arithmetic operation says whether its result can overflow.
4. **No dead code.** A block holds no statement after one that never completes (`return`, `break`, `continue`, a `loop` without `break`, an `if` whose two blocks never complete). The checker checks such a statement, then leaves it out.
5. **A program with an error has no checked program.** The lowering never has to doubt its input.

## 2. Level 0

### 2.1 Accepted

| Construct | At level 0 |
| --- | --- |
| Types | `Integer`, `Boolean`, `String`, written or inferred. A function without result is `Void`. |
| Literals | Integers in the bounds of `Integer` on the target, `true`, `false`, strings, templates whose parts are integers, Booleans or strings. |
| Declarations | `let` and `mutable`, with or without a type, always with a value. |
| Assignment | `=`, `+=`, `-=`, `*=` on a `mutable` value. |
| Arithmetic | `+`, `-`, `*` and the prefix `-` on integers. `+` on two strings. |
| Comparisons | `==`, `!=` on two values of the same type. `<`, `<=`, `>`, `>=` on two integers or two strings, and their chains. |
| Logic | `and`, `or`, `not` on Booleans. A condition is a Boolean: nothing else is true or false. |
| Conditions | `if`, `else if`, `else`, as a statement or as a value. |
| Loops | `while`, `loop`, `break`, `continue`. |
| Functions | Declared at the top level, called by their name with one argument per parameter. `return`. The functions of a file can be called above their declaration. |
| Built-ins | `console.log` and `console.error`, with any number of integers, Booleans and strings. |

### 2.2 Refused with `E-LEVEL-1`

Everything else the parser accepts gets one `E-LEVEL-1` error that names the construct and its level. The checker gives the refused expression no type and reports nothing more about it.

The main ones: floats, `/`, `//`, `%%`, `**`, sized and ranged integers, objects, arrays, tuples, type declarations, unions, optionals, `when`, `for`, `throws`, `try`, `catch`, tests (level 1); generics, methods, destructuring, default and named arguments, function values and lambdas, functions declared inside a block, a function that reads a top-level value, `import`, `export` (level 2); `use`, `copy`, references (level 3); `async`, `await`, `start` (level 5).

### 2.3 Range analysis

The documentation gives [five rules](../documentation/values/numbers.md#range-analysis). Level 0 applies the part that needs no control flow.

| Expression | Interval |
| --- | --- |
| A literal | Its exact value |
| A value declared with `let` | The interval of the expression that initialized it |
| A `mutable` value, a parameter, the result of a call | The bounds of its type |
| `+`, `-`, `*`, prefix `-` | Interval arithmetic on the exact results |
| An `if` used as a value | The smallest interval that holds both results |

An operation whose interval is inside the bounds of `Integer` has no check. One whose interval is entirely outside is an error. Any other is checked at run time.

The intervals after an assignment, in the branches of a condition and through a loop (rules 2, 4 and 5) arrive at level 1 with the ranged types. Until then, level 0 accepts a program that these rules refuse, and checks at run time an operation that they prove.

### 2.4 Decided for level 0

Decided by Fable on 2026-12-20. Each of these narrows the language for now, and none changes it.

- **A function body reads its parameters and its own values only.** Top-level values that functions share are module values, which level 2 brings with their initialization order.
- **Functions are declared at the top level.** A function inside a block can capture values, so it comes with function values at level 2.
- **`console.log()` without argument writes an empty line**, as in JavaScript. The documentation does not say it.

## 3. Structure

The checker reads the tree in two passes. The first collects the signatures of the top-level functions, so that a call can come before the declaration. The second checks each body once. A function whose result is inferred is checked when the first call needs its type; a call that finds it still being checked is a recursion.

| Module | Decides |
| --- | --- |
| `syntax.rs` | The shape of each node, and the construct and level of every node that level 0 refuses. The only module that matches on `fa_parser::Node`. |
| `check.rs` | The entry point, the state shared by all bodies (functions, diagnostics, top-level names), the written types, and the checked program at the end. |
| `functions.rs` | Signatures, the result of each function (written, `Void` for a block, or inferred), recursion, and calls of functions and of `console`. |
| `statements.rs` | Declarations, assignments, loops, `break`, `continue`, `return`, `if` as a statement, and which statements never complete. |
| `expressions.rs` | The type and the interval of each expression, `if` as a value, and how the end of a block ends: with a value, without one, or never. |
| `scopes.rs` | The state of one body: locals, scopes, the rule of its `return`, the loops around the code. |
| `intervals.rs` | The table of section 2.3 and the overflow verdict of each operation. |
| `codes.rs` | The diagnostic codes, one line each. |

Two rules keep one problem to one diagnostic. An expression with an error has no type, and what uses it reports nothing more. A diagnostic of the checker on a span that the parser already reported as an error is dropped.

## 4. Diagnostics

| Code | Condition | Origin |
| --- | --- | --- |
| `E-LEVEL-1` | A construct of a later level; the message names it and its level. | Architecture rule 5 |
| `E-BOOL-1` | A condition, or an operand of `not`, `and`, `or`, that is not a `Boolean`. | Documented |
| `E-CMP-1` | `==`, `!=` or a comparison between two types. | Documented |
| `E-CMP-2` | An ordering on a `Boolean` (it is checked before `E-CMP-1`). | Documented |
| `E-CMP-3` | A chain that mixes directions. The parser reports chained `==` and `!=` with the same code. | Documented |
| `E-DECL-1` | A name that nothing declares. | Documented |
| `E-DECL-2` | A name declared twice in one scope, a parameter given twice, a top-level value named like a function. | Documented |
| `E-DECL-3` | An assignment to a `let`, a parameter or a function. | Documented |
| `E-DECL-9` | A value without type (`Void`) given a name, or `Void` written as the type of a value. | Documented |
| `E-DECL-10` | A declaration without a value. | Documented |
| `E-DO-2` | `return` at the top level. | Documented |
| `E-IF-1` | An `if` used as a value without `else`. | Documented |
| `E-IF-3` | A branch without a value where the other one has one. | Documented |
| `E-LOOP-12` | `break` or `continue` outside a loop. | Documented |
| `E-LOOP-14` | `break` followed by a name that is not a value: a label. | Documented |
| `E-NUM-7` | An integer literal outside −2^63 to 2^63 − 1. | Documented |
| `E-NUM-10` | An operation whose result is always outside −2^63 to 2^63 − 1. | Documented |
| `E-NUM-18` | `-`, `*`, prefix `-`, or `+` without a string, on a value that is not an integer. | Documented |
| `E-NUM-19` | On JavaScript, a literal or a result always outside ±(2^53 − 1) but inside the native bounds. | Documented |
| `E-OBJ-5` | A member of `console` other than `log` and `error`. | Documented |
| `E-STR-7` | `+` between a string and a value that is not a string. | Documented |
| `E-STR-11` | An interpolated expression without a value. | Documented |
| `E-STR-12` | A printed expression without a value. | Documented |
| `E-TUP-1` | `()` used as a value. | Documented |
| `E-TYPE-1` | A value whose type is not the written one: declaration, assignment, argument, result, `return`. | Documented |
| `EFF020` | A call of a function whose inferred result is being checked: a recursion without a written result type. | Documented |
| `FN011` | A function with a result type whose end, or a `return`, gives no value. | Documented |
| `FN013` | `return` with a value in a function without a written result type. | Documented |
| `FN024` | A call without an argument for a parameter. | Documented |
| `FN025` | A call with more arguments than parameters. | Documented |
| `FN061` | A parameter without a type. | Documented |
| `FN064` | A call of a value that is not a function. | New |
| `TY007` | A type name that does not exist. | Documented |
| `W-BOOL-1` | A condition that is a literal `true` or `false`. | Documented |
| `W-DECL-2` | A parameter or a local value never read, unless its name starts with `_`. A top-level value is a module value, never reported. | Documented |
| `W-DO-1` | A value computed without effect, then dropped: an expression statement, or the end of a block whose value is dropped. | Documented |

"Documented" means the code of the previous implementation's registry, for a condition the documentation states. The parser reports the lexical codes (`E-LEX-*`, `E-NUM-1` to `E-NUM-5`, `E-STR-1` to `E-STR-6`, `E-DECL-8`) itself.
