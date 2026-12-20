# Checker

The checker reads the syntax tree once. It resolves every name, gives every expression its type and reports what is wrong. Its result is the **checked program** ([`checked.rs`](../packages/checker/src/checked.rs)): the only thing the [lowering](compiler-architecture.md#pipeline) reads.

The crate is `fa-checker` (`packages/checker`). The language is specified in [`documentation/`](../documentation/README.md): this page only says which part of it each level accepts, and what the documentation leaves open.

## 1. The checked program

1. **One shape per meaning.** `a += 1` is an assignment of `a + 1`. `a == b` is a chain of one comparison. A group `(a)` disappears. The lowering never sees two forms of the same thing.
2. **Every name is an identifier.** A use of a value holds a `LocalId`, a call holds a `FunctionId` or a built-in. No later stage looks a name up.
3. **Every expression has its type**, and every arithmetic operation says whether its result can overflow.
4. **No dead code.** A block holds no statement after one that never completes (`return`, `break`, `continue`, a `loop` without `break`, an `if` whose two blocks never complete). The checker checks such a statement, then leaves it out.
5. **A program with an error has no checked program.** The lowering never has to doubt its input.
6. **Bounded depth.** No block and no expression nests deeper than `MAXIMUM_DEPTH` (256). A chain of operands, of comparisons or of `else if` counts one level per link. Code beyond the bound gets `E-LIMIT-1`, which asks to split it. Every later stage walks the checked program with plain recursion and relies on this bound, and the checker respects it in its own walk.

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

The main ones: floats, `/`, `//`, `%%`, `**`, the integers that [section 5.1](#51-sized-and-ranged-integers) still refuses (`Int64`, `UInt64`, `Int128`, `UInt128`, conversions, constants and methods of integers), objects, arrays, tuples, type declarations, unions, optionals, `when`, `for`, `throws`, `try`, `catch`, tests (level 1); generics, methods, destructuring, default and named arguments, function values and lambdas, functions declared inside a block, a function that reads a top-level value, `import`, `export` (level 2); `use`, `copy`, references (level 3); `async`, `await`, `start` (level 5); a name that starts with `@` (level 7).

A name with a meaning of its own is refused as an ordinary name: `self` as a parameter (methods, level 2), a name that starts with `#` (private members, level 1).

### 2.3 Range analysis

The documentation gives [five rules](../documentation/values/numbers.md#range-analysis). Level 0 applies the part that needs no control flow.

| Expression | Interval |
| --- | --- |
| A literal | Its exact value |
| A value declared with `let` | The interval of the expression that initialized it |
| A `mutable` value, a parameter, the result of a call | The range of its type |
| `+`, `-`, `*`, prefix `-` | Interval arithmetic on the exact results |
| An `if` used as a value | The smallest interval that holds both results |

An operation whose interval is inside the range of the type it is checked against (`Integer` at level 0, [section 5.1](#51-sized-and-ranged-integers) for the others) has no check. One whose interval is entirely outside is an error. Any other is checked at run time, and the interval after it is the part inside the range.

The intervals after an assignment, in the branches of a condition and through a loop (rules 2, 4 and 5) arrive with the next slice of level 1. Until then, the checker accepts a program that these rules refuse, checks at run time an operation that they prove, and refuses a value that only they prove to fit.

### 2.4 Decided for level 0

Decided by Fable on 2026-12-20. Each of these narrows the language for now, and none changes it.

- **A function body reads its parameters and its own values only.** Top-level values that functions share are module values, which level 2 brings with their initialization order.
- **Functions are declared at the top level.** A function inside a block can capture values, so it comes with function values at level 2.
- **`console.log()` without argument writes an empty line**, as in JavaScript. The documentation does not say it.
- **A declaration cannot take a name of the [prelude](../documentation/architecture/modules.md#prelude)** (`console`, `Integer`, `Math`, …). The documentation allows it with a warning. Level 0 refuses it with `E-LEVEL-1`, so that `console.log` and the written types always mean the prelude. Shadowing arrives with the name lookup of level 2.
- **A top-level value used above its declaration is refused with `E-LEVEL-1`.** The documentation initializes module values in the order of their dependencies, which level 2 brings.
- **Only a `loop` without `break` never completes.** The documentation gives it the type `Never` and says nothing of `while true`, which completes.
- **A function whose body never completes has no result**: its inferred type is `Void`. `Never` arrives at level 1.
- **`return` takes no value in a function that gives none**, not even a call without result: `return console.log(text)` is refused like `return 1`. The documentation says that `return` has no value there.
- **A name marked with `@` or `#` is refused where the checker meets it**, at its declaration and at its uses. Under a refused construct nothing is visited, as for any refusal: a function whose parameter is marked is refused once, at the parameter.
- **A recursive procedure needs no written result.** The documentation asks a function that calls itself, directly or through other functions, to declare its return type, and says that `Void` is not written on a declaration, since a block without a return type already returns nothing. So a block body without a written result has a known result, and a call of it has no value, even from its own body. `EFF020` goes to the functions whose result is inferred from an expression body.

### 2.5 Reference rules

The documentation forbids assigning a value while an expression still holds it: `x = if ready { x = 1; 2 } else { 3 }`, or a string read on the left of a `+` whose right side assigns it. These are rules of [reference checking](../documentation/advanced/reference-checking.md), which arrives at level 3. Until then, level 0 accepts these programs, and the [lowering](lowering.md) gives them one meaning: operands are evaluated from left to right, and a value read before an assignment keeps what it read.

## 3. Structure

The checker first reads the signature of every top-level function, so that a call can come before the declaration. It then checks each body once, in the order of the file, or earlier: a call of a function without a written result whose body is not checked yet checks that body there, one level deeper (a long chain of such functions ends with `E-LIMIT-1`, which tells to write a result type). A call of a function whose inferred result is still being checked has no type and reports nothing; a call of a function with a known result (written, or `Void` for a block body) always has its type. Every resolved call is recorded, dead code included, and at the end every function with an inferred result that reaches itself through these calls gets `EFF020`, even when its inference succeeded through a written result. Each call met without a result while its body is checked lies on such a cycle, so no result is lost silently. Last, the checker checks the top-level statements.

| Module | Decides |
| --- | --- |
| `syntax.rs` | The shape of each node, after removing its groups, and the construct and level of every node and name that level 0 refuses (`@` and `#` names included). The only module that matches on `fa_parser::Node`. |
| `check.rs` | The entry point, the state shared by all bodies (functions, top-level names, diagnostics, depth), the prelude and its levels, the names a declaration can't take, the written types (ranged integers included), and the checked program at the end. |
| `functions.rs` | Signatures, the bodies and when they are checked, the result of each function (written, `Void` for a block, or inferred), calls of functions and of `console`, and the cycles of calls. |
| `statements.rs` | Blocks, declarations, assignments, loops, `break`, `continue`, `return`, and the statements a block never reaches, which are checked and left out. |
| `expressions.rs` | The type, the interval and the effects of each expression, the type each arithmetic result is checked against, whether an integer fits the type expected, and `if`, as a statement or as a value, in one walk. |
| `scopes.rs` | The state of one body: locals, scopes, the rule of its `return`, the number of loops around the code. |
| `intervals.rs` | The table of section 2.3 and the overflow verdict of each operation against a range. |
| `codes.rs` | The diagnostic codes, one line each. |

Every checked expression comes with its effects: whether it has an effect, whether it can reach a `break` of the innermost loop, and whether it completes. A block adds up the effects of the statements it reaches, so that a `loop` completes only when its body reaches a `break`, and a dropped value without effect gets `W-DO-1`. Where the type is expected (a written type, a parameter, a result), it is passed down, and each branch of an `if` is checked against it.

The depth of rule 6 is one counter. A block or an expression adds one level, a chain of `n` operands, comparisons or `else if` adds `n − 1` levels before anything is built, and code beyond `MAXIMUM_DEPTH` is not checked: the first gets `E-LIMIT-1`, once per file. An `else if` chain is parsed and checked link by link, without recursion. The parser refuses code nested deeper than 128, and the functions on the recursive path keep small frames (each arm of a `match` is a call), so that the deepest code the parser accepts is checked on a 2 MB thread in a debug build.

Three rules keep one problem to one diagnostic. An expression with an error has no type, and what uses it reports nothing more: a name whose declaration failed or was refused is still declared, without type; a function with a refused signature is not checked and its calls report nothing. A diagnostic of the checker on a span that the parser already reported as an error is dropped, and a literal the parser reported has no value. `W-DECL-2` is reported only for a body checked without error. A marked name (`@`, `#`) is refused where the checker meets it, and nothing under a refused construct is visited. A refused `type`, destructuring, `static` or `async` declaration may still report again at its uses: these cascades end when their level lands, and silencing them would need code that the level rewrites. On a tree with syntax errors the checker only promises not to panic and not to repeat the parser at the same place: the driver never checks such a file ([driver](driver.md), section 5).

## 4. Diagnostics

| Code | Condition | Origin |
| --- | --- | --- |
| `E-LEVEL-1` | A construct of a later level; the message names it and its level. This includes a name starting with `@` or `#`, a `self` parameter, a declaration that takes a name of the prelude, a name of the prelude of a later level, a name of the prelude used as a value (level 0 only calls `console.log` and `console.error`), `break` followed by a value, and a top-level value used above its declaration or in a function. | Architecture rule 5 |
| `E-LIMIT-1` | Code that nests deeper than `MAXIMUM_DEPTH` (rule 6): “This code nests deeper than 256 levels: split it into smaller parts”, followed, inside a chain of inferred results, by “or write the result type of `f`”. Reported once per file. | New |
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
| `E-LOOP-14` | `break` followed by a name that is not a value, a function nor a name of the prelude: a label. | Documented |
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
| `EFF020` | A function with an inferred result (expression body, no written result) that calls itself, directly or through other functions, at its name. | Documented |
| `FN011` | A function with a result type whose end, or a `return`, gives no value. | Documented |
| `FN013` | `return` with a value in a function without a written result type. | Documented |
| `FN024` | A call without an argument for a parameter. | Documented |
| `FN025` | A call with more arguments than parameters. | Documented |
| `FN061` | A parameter without a type. | Documented |
| `FN064` | A call of a value that is not a function. | New |
| `TY007` | A type name that does not exist, or a name of the prelude of level 0 that is not a type (`console`). | Documented |
| `W-BOOL-1` | A condition that is a literal `true` or `false`. | Documented |
| `W-DECL-2` | A parameter or a local value never read, unless its name starts with `_`. A top-level value is a module value, never reported. | Documented |
| `W-DO-1` | A value computed without effect, then dropped: an expression statement, or the end of a block whose value is dropped. | Documented |

"Documented" means the code of the previous implementation's registry, for a condition the documentation states. The parser reports the lexical codes (`E-LEX-*`, `E-NUM-1` to `E-NUM-5`, `E-STR-1` to `E-STR-6`, `E-DECL-8`) itself.

## 5. Level 1

Level 1 arrives in [slices](tasks/Implement%20language%20level%201.md). Each slice lifts refusals of section 2.2 and says here what it accepts, what the checked program gains and what the documentation left open.

### 5.1 Sized and ranged integers

The documentation is [numbers](../documentation/values/numbers.md): "Integers", "Integer types are ranges", "Minimum and maximum values", "Ranges through arithmetic" and "Overflow".

**Accepted.**

| Construct | Rule |
| --- | --- |
| `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32` | As the type of a value, a parameter or a result. |
| `Integer<min = a, max = b>`, and the same on a sized type | `min` and `max` are integer literals, with or without a minus sign, each optional. The range is inside the range of the type it refines, and its minimum is not above its maximum. |
| A value where an integer type is expected | Accepted when its interval (section 2.3) is inside the range of the type. A literal is accepted when its value is. |
| Arithmetic where an integer type is expected | Its exact result is checked against that type: an interval inside the range has no check, one entirely outside is an error, any other is checked at run time. |
| Arithmetic without an expected type | The result has the base type of its operands: the one whose range contains the others. The operands are the values of the whole expression, so `a + b + c` takes the base type of `a`, `b` and `c`. A literal operand adapts to the other operands and contributes its exact value; an expression made of literals only gives an `Integer`. |
| An operand of another arithmetic operation, a printed value, a part of a template | An intermediate result: it is checked against `Integer` only, whatever the types of its operands. |
| Comparisons | Between any two integers, on their exact values. |
| An `if` used as a value without an expected type | The documented join: a literal branch adapts to the other branch; two integer types whose ranges overlap are refused. |

**Still refused with `E-LEVEL-1`.** `Int64`, `UInt64`, `Int128`, `UInt128` (slice 25), a bound that is not a literal, the conversion calls like `Int8(value)` (slice 16), the constants of a type like `Int8.maxValue`, the methods of integers, `type` aliases.

**The checked program.** `Type::Integer` holds the range of the type and the name that a stop prints, written as the documentation writes the type: `Int8`, `Integer<min = 0, max = 200>`. Two integer types are the same type when they have the same base and the same range. The type of an arithmetic expression is the type its result is checked against. The lowering gives each local the range of its type and each check the name of the type of its expression.

**Decided for this slice.** Decided by Fable on 2026-12-20.

- **An intermediate result is checked against the `Integer` of the target.** The documentation says that an intermediate result only has to fit in an `Int64`. On JavaScript a number is exact up to 2^53 − 1 only, so the product of two `Int32` is checked against that bound and stops with the name `Integer`.
- **An invalid range is an error** (`E-NUM-13`): a minimum above the maximum, or a bound outside the type refined. The documentation makes an empty range the type `Never` where a bound is computed from a generic parameter, which level 2 brings.
- **The rules of flow come with the next slice.** A `mutable` value, a parameter and the result of a call still have the interval of their type, as at level 0. A program that needs a guard to prove a range (`if a >= 0 { let positive: UInt8 = a }`) is refused until then.
- **A value that goes to no place of its own uses the exact result.** The documentation says it of a comparison. A printed value and a part of a template are the same case: `console.log(a + b)` with two `Int8` writes 200 and does not stop, because no `Int8` receives the sum. Only a value that gets a name, a parameter or a result has a type to fit.
- **The base type comes from every value of the expression.** `a + b + c` with an `Int8`, a `UInt8` and an `Int16` is an `Int16`: the intermediate results are exact, so only the type of the whole expression is chosen. Folding from the left would refuse it at `a + b`.
- **Only a literal branch adapts in an `if`**, as the documentation says: `if ready { 1 + 1 } else { level }` with `level: Int8` gets `E-IF-2`.
- **A bound equal to the bound of the type refined is not part of the type.** `Int16<min = -32768>` is `Int16`, and a stop prints it so.
- **A bound outside ±(2^53 − 1) on `Integer` is `E-NUM-19`** on JavaScript, and accepted for native code.
- **The messages leave out the advice that does not work yet.** “`c` may not fit in an `Int8`” gains “narrow it” with the flow rules and “convert it with `Int8(c)`” with the conversions.

| Code | Condition | Origin |
| --- | --- | --- |
| `E-NUM-6` | An integer literal that does not fit the type expected. | Documented |
| `E-NUM-13` | An invalid ranged type. | Documented |
| `E-NUM-14` | A value that is not arithmetic (a name, a call) whose interval is not inside the type expected. | Documented |
| `E-NUM-15` | Arithmetic without an expected type on two integer types of which neither contains the other. | Documented |
| `E-NUM-10` | Also an arithmetic result always outside the range of the type it is checked against: “200 doesn't fit in an `Int8`”. | Documented |
| `E-NUM-19` | Also a bound of `Integer<…>` outside ±(2^53 − 1) on JavaScript but inside the native bounds. | Documented |
| `E-IF-2` | An `if` value without an expected type whose branches give two integer types that overlap, neither a literal. Two that do not overlap form a union, refused with `E-LEVEL-1`. | Documented |
