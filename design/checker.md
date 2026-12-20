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
