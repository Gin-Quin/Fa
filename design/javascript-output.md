# JavaScript output

The JavaScript generator turns the [intermediate representation](intermediate-representation.md) (IR) into the code a JavaScript developer would have written. It decides the shape of the text and nothing about the meaning of the program.

The crate is `fa-codegen-js` (`packages/codegen-js`). It depends on `fa-ir` only.

## 1. Principles

1. **The output is correct before it is pretty.** The direct translation of section 3 is complete on its own. The presentation of section 4 only rewrites it, and each rewrite says why it keeps the order of evaluation.
2. **The output reads like handwritten code.** Source names are kept, an expression is written as one expression, a `while` is a `while`.
3. **Nothing is wrapped.** An integer is a number, a string is a string, a function is a function. A helper appears only where a check must run.
4. **What the generator cannot write correctly, it refuses.** `generate` gives an error that names the construct. It never writes code that may be wrong.

## 2. Three steps

| Step | Reads | Produces |
| --- | --- | --- |
| Translate | IR | A JavaScript tree: one statement per IR statement |
| Present | JavaScript tree | The same program with fewer names and the usual forms |
| Print | JavaScript tree | Text, with the parentheses the precedence needs |

The JavaScript tree holds only what the output uses: declarations, assignments, `if`, `while`, `break`, `continue`, `return`, calls, operators, literals, templates.

## 3. Translation

### 3.1 Module

The output is one ECMAScript module: the functions in the order of the IR, then the statements of the entry at the top level, then the helpers the program uses. When the entry holds a `return`, its statements go in a function `$entry` that the module calls.

### 3.2 Names

| IR | JavaScript |
| --- | --- |
| `name` | `name` |
| `name.1` | `name$1` |
| `%0` | `$0` |
| A name that is a reserved word of JavaScript, a global the output uses (`console`, `process`, `BigInt`, `String`), or a local that has the name of a function of the program | The name followed by `$` |

No identifier of Fa contains `$`, so these names and the helpers never meet a source name. A local that has the name of a function is renamed because JavaScript hides the function in the whole block, the initializer of the local included.

### 3.3 Statements and values

| IR | JavaScript |
| --- | --- |
| `local x: T = value` | `const x = value;` or `let x = value;` when the function assigns `x` again |
| `local x: T` | `let x;` |
| `x = value` | `x = value;` |
| `call f(a, b)` | `f(a, b);` |
| `if c { … } else { … }` | `if (c) { … } else { … }` |
| `loop @0 { … }` | `while (true) { … }` |
| `break @0`, `continue @0` | `break;`, `continue;` when the label is the innermost loop. Otherwise the loop is labeled `loop0:` and the statement names it. |
| `return x` | `return x;` |
| `add`, `subtract` without check | `a + b`, `a - b` |
| `multiply` without check | `a * b + 0` |
| `negate` without check | `0 - a` |
| `add`, `subtract`, `multiply`, `negate` with `or stop` | `$add(a, b, "Integer", "main.fa:5:6")`, and likewise `$subtract`, `$multiply`, `$negate` |
| `equal`, `not_equal` | `a === b`, `a !== b` |
| `less`, `less_or_equal`, `greater`, `greater_or_equal` | `a < b`, `a <= b`, `a > b`, `a >= b` |
| `not` | `!a` |
| `concatenate` | `a + b` |
| `to_text` | `String(a)`; `a` for a string |
| `console.log`, `console.error` | `console.log(a, b)`, `console.error(a, b)` |
| An integer, a Boolean, a string constant | `42`, `-7`, `true`, `"text"` with the escapes of JavaScript |

**An integer is never `-0`.** JavaScript prints `-0` and Fa has one zero. Only a multiplication and a negation can make it, so they are written `a * b + 0` and `0 - a`, and no other operation has to care.

**Strings compare like in the IR.** `<` on two JavaScript strings compares UTF-16 code units.

### 3.4 Checks and stops

An operation with `or stop` calls a helper. The helper computes with numbers, and a result outside the safe integers is always detected: rounding never brings it back inside. It then computes the exact result again with `BigInt` for the message.

```js
function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) $overflow(BigInt(left) + BigInt(right), type, place);
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
```

### 3.5 Refused at level 0

An integer type that is not `Int53`: the wider ones are `BigInt` values, and the narrower ones need their own bounds in the helpers. Both arrive at level 1.

## 4. Presentation

Each rewrite works on the JavaScript tree and keeps the order in which the calls and the checks run.

| Rewrite | From | To | Why the order holds |
| --- | --- | --- | --- |
| Fold a temporary | `const $0 = f(a); const $1 = $0 + b;` | `const $1 = f(a) + b;` | See below |
| Drop an unused name | `const $0 = f(a);` never read | `f(a);` | The call still runs |
| `while` | `while (true) { if (!c) break; … }` | `while (c) { … }` | The test runs at the start of each round in both forms |
| `&&` | `let $0 = a; if ($0) { $0 = b(); }` | `a && b()` | `b()` runs only when `a` is true in both forms |
| `\|\|` | `let $0 = a; if (!$0) { $0 = b(); }` | `a \|\| b()` | `b()` runs only when `a` is false |
| Conditional | `let $0; if (c) { $0 = a; } else { $0 = b; }` | `c ? a : b` | One side runs in both forms |
| `else if` | `else { if (c) { … } }` | `else if (c) { … }` | Same statements |
| Template | `"fib(" + String(i) + ") = " + String(n)` | `` `fib(${i}) = ${n}` `` | Same operands in the same order |

**Folding a temporary** replaces its single read by its value. It applies when all of these hold:

- the temporary is declared with a value and read exactly once in the function;
- the read is in a later statement of the same block (the test of an `if` and the operand of a `return` count);
- every statement between the declaration and the read is itself a temporary folded into that same statement;
- in the reading statement, the folded temporaries appear from left to right in the order of their declarations.

So the calls and the checks run in the order of the IR. A local read moves earlier or later only across folded temporaries, never across an assignment, and no statement of level 0 changes a local of another function.

The rewrites of `&&`, `||` and the conditional apply only when each side is one expression after folding. Their result is a temporary like any other, so it folds again into the statement that reads it.

## 5. Tests

| Test | Checks |
| --- | --- |
| Golden files | An IR program and the JavaScript expected for it, side by side |
| Runs | Each program of the IR corpus (`conformance/ir/`) is generated, run with Bun, and compared with the output, the exit status and the standard error it announces |
| Presentation off | The same runs with the direct translation only: both forms behave the same |

## 6. Decisions

Decided by Fable on 2026-12-20.

- **Helpers for the checks, not inline tests.** `$add(i, 1, …)` reads better than a test after each operation, and the engines inline a function this small.
- **`-0` is prevented where it is made**, not hidden where it is printed. One rule in two operations, instead of one in every place that can observe a number.
- **A JavaScript tree between the IR and the text.** Folding needs nested expressions, which the IR does not have by design. The tree is small and private to the generator.
- **The helpers are written at the end of the module**, only the ones the program uses. A shared runtime module arrives with the modules of level 2.
