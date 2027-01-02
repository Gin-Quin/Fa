# Checker

The checker reads the syntax tree. It resolves every name, gives every expression its type and reports what is wrong. Its result is the **checked program** ([`checked.rs`](../packages/checker/src/checked.rs)): the only thing the [lowering](compiler-architecture.md#pipeline) reads.

The crate is `fa-checker` (`packages/checker`). The language is specified in [`documentation/`](../documentation/README.md): this page only says which part of it each level accepts, and what the documentation leaves open.

## 1. The checked program

1. **One shape per meaning.** `a += 1` is an assignment of `a + 1`. `a == b` is a chain of one comparison. A group `(a)` disappears. The lowering never sees two forms of the same thing.
2. **Uses refer to resolved declarations.** Values use `LocalId`. Module locals refer to a `ModuleId`, the position of their storage in the program. A direct call names a `FunctionId` or a built-in, an indirect call holds a function expression, and a closure lists its captures. Lowering receives every destination and projection already chosen. These indices belong to one checked program. Each function, module value and nominal type also has [an identity](../packages/checker/src/identity.rs), a number made from its file, its name and its generic arguments, which [names it across revisions](incremental-compilation.md#identity-across-edits). It never depends on the order of the checks.
3. **Every expression has its type**, and every arithmetic operation says whether its result can overflow. The program's store, `Types`, holds each string of a [literal type](#520-unions), each [union](#520-unions) by its alternatives, each [object](#518-types-and-objects) by its fields, each [array](#524-arrays) by its item type and storage, each [table](#76-maps-and-sets) by its kind and item, each function by its signature and each [named union member](#523-named-unions) by its declaration, once. The lowering reads the store to write the type. A name given by `type` stands for the type it names.
4. **No dead code.** A block holds no statement after one that never completes by its kind (`return`, `break`, `continue`, a `loop` without `break`, a call of a function of type `Never`, a `throw`, an `if` or a `do` whose blocks never complete). The checker checks such a statement, warns `W-DO-2` on the first one of the block, then leaves it out.
5. **A program with an error has no checked program.** The lowering never has to doubt its input.
6. **Bounded depth.** No block and no expression nests deeper than `MAXIMUM_DEPTH` (256). A chain of operands, of comparisons or of `else if` counts one level per link, as the checked program nests it: `n` operands are `n − 1` levels, and the operands one more. Code beyond the bound gets `E-LIMIT-1`, which asks to split it. After it, no generic function gets a new instance: a body that asks for two endless ones would double the work at each level. Every later stage walks the checked program with plain recursion and relies on this bound, and the checker respects it in its own walk.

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

The checker reports a construct outside the current [language level](compiler-architecture.md#language-levels) once, with its level. It gives the refused expression no type and avoids cascading errors at its uses. [Section 5](#5-level-1) describes the additions to the original level 0 subset.

[Section 7](#7-level-2) describes the additional scopes, generic declarations, methods, function values, patterns, maps and sets. The level tables describe successive additions. A restriction that a later section lifts applies only to the earlier subset.

A `use` alias can select a namespace or a declaration. [Section 8](#8-level-3) covers references, effects, requirements and recursive types, and [section 9](#9-level-5) tasks, `await` and `start`. Reactive constructs require level 6. Pools and foreign declarations require level 7. [Section 11](#11-level-7) covers iterators and compile-time code.

### 2.3 Range analysis

The documentation gives [five rules](../documentation/values/numbers.md#range-analysis). The checker applies them with the facts of [section 6](#6-facts-and-contracts), on intervals ([section 5.2](#52-facts-in-branches)).

| Expression | Interval |
| --- | --- |
| A literal | Its exact value |
| A name | The interval of its place in the facts at that point |
| A parameter, the result of a call | The range of its type |
| `+`, `-`, `*`, prefix `-` | Interval arithmetic on the exact results |
| An `if` used as a value | The smallest interval that holds the results of the branches that complete |

An operation whose interval is inside the range of the type it is checked against (`Integer` at level 0, [section 5.1](#51-sized-and-ranged-integers) for the others) has no check. One whose interval is entirely outside is an error. Any other is checked at run time, and its result is known by its type only ([section 6.6](#66-overflow)).

The intervals through a loop (rule 4) are those of [section 5.3](#53-facts-in-loops).

### 2.4 Decided for level 0

The following decisions describe the original subset on 2026-12-20. The notes indicate where the checker has since extended it.

- **Function bodies initially had only parameters and locals.** Level 2 adds [module values](#71-files-and-startup) and captures.
- **Functions initially appeared only at the top level.** A block can now declare a function and give it access to its enclosing values.
- **`console.log()` without argument writes an empty line**, as in JavaScript. The documentation does not say it.
- **Lookup now tries the [prelude](../documentation/architecture/modules.md#prelude) last.** A declaration that hides one of its names gives `W-DECL-1`.
- **Forward references to module values** now participate in dependency ordering.
- **Only a `loop` without `break` never completes.** The documentation gives it the type `Never` and says nothing of `while true`, which completes: the code after a `while true` is kept, and the code after a `loop` without `break` warns `W-DO-2`.
- **A function whose body never completes has no result**: its inferred type was `Void` at level 0. Since level 1 a body written as an expression that never completes, and holds no `return`, gives `Never`. A block without a written type stays `Void` ([section 5.13](#513-never)).
- **`return` takes no value in a function that gives none**, not even a call without result: `return console.log(text)` is refused like `return 1`. The documentation says that `return` has no value there.
- **A `#` name is private** to a namespace or type.
- **A recursive procedure needs no written result.** The documentation asks a function that calls itself, directly or through other functions, to declare its return type, and says that `Void` is not written on a declaration, since a block without a return type already returns nothing. So a block body without a written result has a known result, and a call of it has no value, even from its own body. `EFF020` goes to the functions whose result is inferred from an expression body.

### 2.5 Reference rules

The documentation forbids assigning a value while an expression still holds it: `x = if ready { x = 1; 2 } else { 3 }`, or a string read on the left of a `+` whose right side assigns it. These are rules of [reference checking](../documentation/advanced/reference-checking.md), which [section 8](#8-level-3) implements. A loaded scalar is not a reference: operands are evaluated from left to right, and a value read before an assignment keeps what it read. Any other operand is [held until its operation runs](../conformance/level-3/references/held-operands.fa), as `use` would hold its place. A later operand can change its contents, which the operation then sees. Replacing or removing what is held gives `EFF001` or `REF013`. The checker reads the length and the facts of each argument again once the last one has run, so a contract describes the values that the call receives.

## 3. Structure

The checker registers the declarations of all supplied files, resolves aliases, reads predicate signatures, resolves declared types and reads the remaining signatures. A default can need a signature or an inferred result earlier, just as a signature can need a type declared later ([section 5.18](#518-types-and-objects)). A declaration is checked once, even when a loop rehearsal needs it first. The checker reads each body once, in the order of the file, or earlier: a call of a function without a written result, or of a predicate, whose body is not checked yet checks that body there, one level deeper (a long chain of such functions ends with `E-LIMIT-1`, which tells to write a result type). [Level 3](#8-level-3) reads some bodies again: a recursive group until its effects no longer grow, and a local function for each set of changes that a callback makes. A call of a function whose inferred result is still being checked has no type and reports nothing; a call of a function with a known result (written, or `Void` for a block body) always has its type. Every resolved call is recorded, dead code included, and at the end every function with an inferred result that reaches itself through these calls gets `EFF020`, even when its inference succeeded through a written result. Each call met without a result while its body is checked lies on such a cycle, so no result is lost silently. The errors of a function whose body is an expression without `throws` are inferred by the same walk: a call checks that body first, a call met while they are still inferred reads none, and the function gets `EFF020` when it reaches itself and its errors are not none ([section 5.25](#525-errors)). It checks module initializers and top-level statements, finishes the referenced functions, chooses the startup order and checks generic declarations under their constraints.

| Module | Decides |
| --- | --- |
| `syntax.rs` | The only module that matches `fa_parser::Node`. Exposes declarations, paths, patterns, function signatures, expressions and the level of a later construct. |
| `lib.rs` | Public entry points, targets and check results. |
| `checked.rs` | The checked program, its tables of types and its walk over statements and expressions. |
| `check.rs` | Shared checker state, entry points, diagnostics, depth, prelude availability, type expressions and assembly of a complete program. |
| `objects.rs` | The types declared with `type` and their resolution, object types, object literals and their spreads, the fields an update assigns, the read of a field (a member of another type goes to `members.rs`), the safe access `?.`, the call of an object type, defaults and writable paths. |
| `record_stores.rs` | Preservation of record alternatives across stores, nested conversions and joins. |
| `object_unions.rs` | Object alternatives, the choice of a literal’s destination, shared fields and discriminants. |
| `field_facts.rs` | Observations of fields and tuple positions, their length and alternative, and the paths affected by a write. |
| `fields.rs` | Structural flag types, key sets, union, difference, membership and the range proof for conversion. |
| `enumerations.rs` | Enumeration declarations, member lookup and the range proof for an explicit integer conversion. |
| `named_unions.rs` | Named union declarations, member lookup, construction forms, the value a pattern binds and selection of object data. |
| `iteration.rs` | Loop counters, indexed places for array items and code points for string iterations. |
| `ranges.rs` | Stored ranges, missing endpoints and membership. |
| `slices.rs` | Shared half-open bounds of array and string slices. |
| `bytes.rs` | Byte constructors, length facts and UTF-8 conversion with the invalid position on failure. |
| `strings.rs` | UTF-16 lengths of literals and templates, code point and code unit reads, string operations and searches. |
| `arrays.rs` | List literals, the length of an array and the two bounds of an index. |
| `construction.rs` | Copying constructors, expected item types and capacity hints. |
| `array_methods.rs` | Writable receivers, length changes, reordering and sums. |
| `indices.rs` | Signed positions, bounds proofs, failure paths and optional reads. |
| `testing.rs` | Declarations of a test file, namespace groups, names and the initial state of each test. |
| `errors.rs` | The type after `throws`, `throw`, the code that `try` or `catch` covers, a call that can fail, the errors that leave a body and their comparison with the declared ones. |
| `membership.rs` | Membership in a stored range, a flag set, an array, a set or the keys of a map. |
| `members.rs` | The members of the built-in types, in one table: a property (`items.length`), a method (`ratio.round()`) and a constant of a type (`Float.nan`), with the refusal of each wrong form. |
| `tuples.rs` | The written forms of tuples: the type `Tuple<…>`, the literal `(a, b)`, commas without parentheses, and the read of an item `pair[0]`. |
| `components.rs` | The type of the elements of a component, the functions that compute their properties, and in its submodules the renderers, the primitives and what an element captures. `functions/instances.rs` writes the function that creates an instance. |
| `functions/arguments.rs` | Direct calls with named or omitted arguments, including the internal functions that evaluate defaults. |
| `functions.rs` | Function signatures, bodies and calls. Its submodules handle local functions, lambdas, methods, function values, factories, partial application, composition, console functions and variadic parameters. |
| `contracts.rs` | Conditions published by a signature, checks at calls and returns, field inputs and predicate expansion. |
| `statements.rs` | Blocks, declarations, the type that a value gives to a name or a field, assignments of a local, of a field or of an item, updates (`.=`), loops (a `loop` as a statement or as a value), `break`, `continue`, `return`, `assert`, and the statements a block never reaches, which are checked, warned about and left out. |
| `values.rs` | What checking an expression gives: its type, its interval, its condition and its effects, a block as a value, one way to a joined value, and what the place of an expression wants of it. |
| `expressions.rs` | The dispatch over the kinds of expression, whether a value goes where a type is expected (an integer: whether it fits), literals, templates, names, and the read of a local narrowed by the facts. |
| `arithmetic.rs` | Negation and the arithmetic operators, the type each result is checked against, the overflow verdict, and the divisor and exponent that the facts must prove valid. |
| `parsing.rs` | Conversions from decimal text and enumeration names, with checked failure paths. |
| `math.rs` | Extrema, clamping and absolute values. |
| `integer_methods.rs` | Checked, wrapping and saturating arithmetic. |
| `bits.rs` | Bit operations and shift bounds at the width of the receiver. |
| `big_integers.rs` | Arbitrary precision literals, conversions and arithmetic. |
| `constants.rs` | Closed integer expressions in type arguments and tuple positions. |
| `comparisons.rs` | Chains of comparisons, with the facts through a chain and the condition each comparison gives. |
| `logic.rs` | `not` (the one negation of a Boolean), `and`, `or` and `??`, with the facts through each, the refusal of a left side of `??` or `?.` that is not an optional, and the condition of an `if`, a `while`, an `assert` or a clause, with its two outcomes. |
| `branches.rs` | `do` blocks, `if`, as a statement or as a value, in one walk, and the join of the values of several ways. |
| `when.rs` | The test of a pattern on a subject held once (a value held once, which `?.` uses too), which a branch of `when` and `is` both build, the values that patterns cover, and the `if` chain of a `when`. |
| `integer_set.rs` | A set of integers held as sorted, disjoint intervals. |
| `integer_unions.rs` | Integer alternatives, the interval spanning them and their payload facts. |
| `scopes.rs` | The state of one body: locals, scopes, the facts at the point reached, the rule of its `return`, the errors it may let leave and those that leave so far, what covers a failure at the point reached (`Cover`), the number of loops around the code. |
| `facts.rs` | The facts of section 6: the value that each place names, the interval of each value and the bounds stated between two values, conditions, and the operations learn, prove, write and join, the two outcomes of a condition and what a loop keeps from one rehearsal to the next. |
| `intervals.rs` | Interval arithmetic and the overflow verdict of each operation against a range. |
| `modules.rs` | File and namespace scopes, exports, local declarations, aliases, qualified paths, privacy and names of requested dependencies. |
| `startup.rs` | The storage of module values and how each one starts, at its statement or with an initializer. `order.rs` decides the initializers of each entry or test and reports cycles. |
| `graph.rs` | What each function names, calls and reads, the cycles of calls. |
| `function_names.rs` | The names of the module values that functions and observers can designate, found in the syntax before the bodies are checked. |
| `names.rs` | The declarations by their place and their name, and the owner of each named union and enumeration. |
| `identity.rs` | [Identities](incremental-compilation.md#identity-across-edits) of files, declarations and types, without positions. |
| `portable.rs` | The form of a type that passes from one check to the next. |
| `memory.rs` | What a check [keeps for the next one](incremental-compilation.md#what-a-session-keeps), the choice of the files to check again and the functions taken from the last program. |
| `entry.rs` | The role of the entry file, program arguments, the permitted entry signature and the exported configuration value. |
| `configuration.rs` | The built-in configuration types seen in project files. |
| `generics.rs` | Templates, bindings, inference and specialization. Its submodules handle constraints, arguments, declaration checks, methods, generic callbacks, partial applications and composition. |
| `type_functions.rs` | Type-level decisions, reflection over checked signatures, key sets, collection items, record transformations and string operations. |
| `type_difference.rs` | Subtraction of alternatives, integer ranges and enumeration members. |
| `destructuring.rs` | Source evaluation, nested bindings, defaults, rest values and pattern diagnostics. |
| `literal_parts.rs` | Intervals retained for parts of immutable literals, including nested fields and items. |
| `tables.rs` | Set and map types, key compatibility, duplicate keys, lookups, map targets and membership facts. |
| `table_methods.rs` | Table operations, changes in size and restrictions on growing tables. |
| `pools.rs` | [Pools](pools.md): what adds, removes and designates an element. |
| `relations.rs` | [Relations](relations.md): the sides that a type declares and what they name. Its submodules read and write the links, end them when elements leave, give their effects, and name the element that a lambda receives. |
| `callbacks.rs` | The types and effects of collection callbacks, their arguments, accumulators and result construction. |
| `codes.rs` | The diagnostic codes, one line each. |

Every checked expression comes with its effects: whether it has an effect, whether it can reach a `break` of the innermost loop, and whether it completes. A block adds up the effects of the statements it reaches, so that a `loop` completes only when its body reaches a `break`, and a dropped value without effect gets `W-DO-1`. Where the type is expected (a written type, a parameter, a result), it is passed down, and each branch of an `if` is checked against it.

The depth of rule 6 is one counter. A block or an expression adds one level, a chain of `n` operands or comparisons adds `n − 2` more a chain of `n` `if` adds `n − 1` more and a call of a predicate adds one per part of its condition after the first ([section 5.8](#58-predicate)), before anything is built, and code beyond `MAXIMUM_DEPTH` is not checked: the first gets `E-LIMIT-1`, once per file. An `else if` chain is parsed and checked link by link, without recursion. The parser refuses code nested deeper than 128. With 256-bit bounds, debug builds need more than the default 2 MiB Rust test stack for deep chains. The [workspace configuration](../.cargo/config.toml) sets an 8 MiB stack for Cargo test threads. Hosts calling the checker and lowering on their own threads should provide the same space.

Three rules keep one problem to one diagnostic. An expression with an error has no type, and what uses it reports nothing more: a name whose declaration failed or was refused is still declared, without type; a function with a refused signature is not checked and its calls report nothing. An error in a body stays in this body: its callers still see the result that the function writes, and that it cannot fail when the body has no `try`, no `throw` and no error that it forgot. They are then checked [as if the body were right](../conformance/level-1/errors/the-callers-of-a-refused-body-are-checked.fa). Otherwise, its calls report nothing. A diagnostic of the checker on a span that the parser already reported as an error is dropped, and a literal the parser reported has no value. `W-DECL-2` is reported only for a body checked without error. A marked name (`@`, `#`) is refused where the checker meets it, and nothing under a refused construct is visited. A refused destructuring, `static` or `async` declaration may still report again at its uses: these cascades end when their level lands, and silencing them would need code that the level rewrites. On a tree with syntax errors the checker only promises not to panic and not to repeat the parser at the same place: the driver never checks such a file ([driver](driver.md), section 5).

## 4. Diagnostics

| Code | Condition | Origin |
| --- | --- | --- |
| `CL001` | An inferred declaration or result leaves a collection item type unknown. | Legacy |
| `CL006` | A map literal repeats a known key, even across a spread. | Level 2 |
| `CL010` | A set item or map key would change type on assignment. Rebuild the collection to change the keys. | Level 2 |
| `CL020` | A set item or map key lacks equality, possibly through a nested field. | Level 2 |
| `CL021` | A columnar of values that are not objects. They have no fields to store apart. | Level 7 |
| `CL024` | `sum()` on an array with nonnumeric items. | Legacy |
| `CL025` | `sort()` or `sortInPlace()` on items with no natural order. | Legacy |
| `CL026` | More than one collection type can receive a list literal. Specify its kind. | Level 2 |
| `CL040` | A method can move or remove an existing item of a growing array, a growing pool or a growing columnar. | Legacy |
| `CL060` | The facts exclude an index or a required slice endpoint. | Legacy |
| `CL061` | A fixed capacity must be a closed integer expression within `UInt32`. | Level 1 |
| `CL062` | A literal exceeds its fixed capacity or a push certainly has no room. | Level 1 |
| `E-BOOL-1` | A condition, or an operand of `not`, `and`, `or`, that is not a `Boolean`. | Documented |
| `E-CMP-1` | `==`, `!=` or a comparison between two types. | Documented |
| `E-CMP-2` | An ordering on a Boolean, object, tuple, array or union member (checked before `E-CMP-1`). | Documented |
| `E-CMP-3` | A chain that mixes directions. The parser reports chained `==` and `!=` with the same code. | Documented |
| `E-CMP-5` | A range tested without `in`: `score is 0..60`, or a stored range used as a pattern. The message shows the corrected test. | Documented |
| `E-CMP-6` | A membership test on a receiver such as a string or integer that does not support membership, or on alternatives without a range. | Legacy |
| `E-CMP-7` | An `is` test that the type of its subject decides as never true: `is none` on a value that is never `none`, `name is in 0..5` on a `String`, `is not none` on a `None`, `flag is not true \| false`; and an alternative that the type excludes. | Documented |
| `E-CMP-10` | A binding with `as` after `is` or `is in`. | Parser |
| `E-CONTRACT-1` | A call where a precondition is false or the facts do not prove it. | Decided |
| `E-CONTRACT-2` | A construct outside the condition language of a clause or predicate. | Decided |
| `E-CONTRACT-3` | A return where a guarantee is false or the facts do not prove it. | Decided |
| `E-CONTRACT-4` | An operation in a predicate that can overflow. | Decided |
| `E-CONTRACT-5` | A predicate that calls itself directly or through other predicates. | Decided |
| `E-DECL-1` | A name that nothing declares. | Documented |
| `E-DECL-2` | A name declared twice in one scope, a repeated enumeration or union member name, a parameter given twice, a top-level value named like a function, a parameter named `result` on a function with an `ensures`. | Documented |
| `E-DECL-3` | An assignment to a `let`, a parameter or a function, or through `?.`, which gives a value and not a place. | Documented |
| `E-DECL-4` | An assignment to a field of a `let` or of a parameter, an update (`.=`) of one included: immutability is deep. | Documented |
| `E-DECL-9` | A value without type (`Void`) given a name, or `Void` written as the type of a value. | Documented |
| `E-DECL-10` | A declaration without a value. | Documented |
| `E-DECL-11` | A declaration without a written type whose value has the type `None`: `mutable best = none`. | Documented |
| `E-DECL-15` | A `try` precedes an assignment whose target and operation are safe. | Documented |
| `E-DO-1` | A `do` block without a value where a value is wanted. | Documented |
| `E-DO-2` | `return` at the top level. | Documented |
| `E-DST-2` | A pattern needs another kind of source. | Level 2 |
| `E-DST-3` | An object pattern selects an absent field. | Level 2 |
| `E-DST-4` | A pattern outside a declaration or parameter supplies a default, or a default would replace a resource that the caller keeps. | Levels 2 and 3 |
| `E-DST-5` | A tuple and its binding pattern have different lengths. | Level 2 |
| `E-DST-7` | Two bindings of the same pattern introduce the same name. | Level 2 |
| `E-ERR-1` | `throw` of a value whose type is not errors only. | Documented |
| `E-ERR-2` | `throw` of an error that the function does not declare: “`saveScore` does not declare `ApiError.TimeoutError`”. | Documented |
| `E-ERR-3` | A checked operation or a call can fail and has no handler or propagation. The diagnostic names the possible errors. | Documented |
| `E-ERR-4` | `try` that propagates an error that the function does not declare. | Documented |
| `E-ERR-6` | A `try` in the left operand of a `catch`. | Parser for a direct `try`, checker otherwise |
| `E-ERR-7` | An error is a direct alternative of a written or inferred return type. | Documented |
| `E-ERR-10` | A declared error that never leaves the body, at the `throws`: the message names each one, or says that the function never fails. | Documented |
| `E-GEN-1` | A generic callback accepts fewer types than its parameter promises. | Level 2 |
| `E-GEN-2` | A parameter needs a generic callback and receives an ordinary function or one of the wrong generic shape. | Level 2 |
| `E-IF-1` | An `if` used as a value without `else`, except as an item of a list literal. | Documented |
| `E-IF-3` | A branch without a value where the other one has one. | Documented |
| `E-LEVEL-1` | The construct depends on a later language level. The message names the construct and that level. | Architecture rule 5 |
| `E-LIMIT-1` | Code that nests deeper than `MAXIMUM_DEPTH` (rule 6): “This code nests deeper than 256 levels: split it into smaller parts”, followed, inside a chain of inferred results, by “or write the result type of `f`”. Expanding more than 256 defaults for one omitted field also reaches this limit. Reported once per file. | New |
| `E-LOOP-1` | `for` over a value that cannot be iterated. | Documented |
| `E-LOOP-2` | An iteration uses an array pattern. | Level 2 |
| `E-LOOP-3` | A second name in a `for` over a range. A range has no index. | Decided |
| `E-LOOP-4` | A write can change the structure of the array being iterated, or a `reuse` moves the reference to it. | Documented |
| `E-LOOP-6` | A `for` or a `while` used as a value. A `for` can be an item of a list literal. | Documented |
| `E-LOOP-7` | `break` with a value in a `for` or a `while`. | Documented |
| `E-LOOP-10` | `while let` on a source whose type excludes either a present value or `none`. | Documented |
| `E-LOOP-11` | `break` without a value in a `loop` used as a value. | Documented |
| `E-LOOP-12` | `break` or `continue` outside a loop, or that targets the `for` of a list literal. | Documented |
| `E-LOOP-14` | `break` followed by a name that is not a value, a function nor a name of the prelude: a label. | Documented |
| `E-NAR-1` | An operation, field or index needs one alternative. The message names the union and suggests testing with `is`. A single type with `None` keeps `E-OPT-1`, a condition keeps `E-BOOL-1`. | Documented |
| `E-NUM-6` | An integer literal that does not fit the type expected. | Documented |
| `E-NUM-7` | An integer literal exceeds the supported range in its context. | Documented |
| `E-NUM-8` | A float literal that rounds to infinity, or an integer literal that the expected float type cannot represent exactly. | Documented |
| `E-NUM-9` | A percentage literal lacks its percent sign. | Level 1 |
| `E-NUM-10` | The arithmetic result is always outside the destination range. | Documented |
| `E-NUM-11` | Arithmetic or a comparison between an integer and a float after literals adapt. | Documented |
| `E-NUM-12` | A divisor that is always zero or an exponent that is always negative. | Documented |
| `E-NUM-13` | An invalid condition of an integer type, or the former bounds `<min = …, max = …>`. | Documented |
| `E-NUM-14` | A name or call whose interval can exceed the expected range. | Documented |
| `E-NUM-15` | Arithmetic without an expected type on two integer types of which neither contains the other. | Documented |
| `E-NUM-16` | A possible enumeration member or flag set falls outside the requested integer type. The message proposes a wider type. | Documented |
| `E-NUM-18` | Arithmetic on a value that is not a number, except `+` with a string. | Documented |
| `E-NUM-19` | A literal, result or type bound of `Integer` fits the native range but exceeds ±(2^53 − 1) on JavaScript. | Documented |
| `E-NUM-20` | A shift count is known to be negative or at least the width of the receiver. | Level 1 |
| `E-OBJ-1` | A field of an object literal that its type does not have, written or given by a spread, or a field of an update (`.=`) that its target does not have. | Documented |
| `E-OBJ-2` | An object literal omits a required field with no default. | Documented |
| `E-OBJ-3` | A field given twice in an object literal or an update. | Documented |
| `E-OBJ-4` | An access would expose a private member outside its owner. | Level 2 |
| `E-OBJ-5` | A missing object field, a field read on an enumeration value or a union member without object data, a member of `console` other than `log` and `error`, or a member that a built-in type does not have ([section 5.26](#526-built-in-members)). | Documented |
| `E-OBJ-6` | An object type called like a function: `Point(3, 4)`, or a tuple type: `Pair(3, 4)`. | Documented |
| `E-OBJ-8` | A field written before a spread that gives it again: `{ port = 2, ...defaults }`. | Documented |
| `E-OBJ-10` | An assignment to a `readonly` field or through one, an update (`.=`) included. | Documented |
| `E-OBJ-11` | An assignment targets a computed property such as `length`. | Level 1 |
| `E-OBJ-13` | A right side of `.=` that is not an object literal written in place (the parser), or that holds a spread (the checker). | Documented |
| `E-OBJ-14` | The braces of a block contain fields, or an object contains statements. The diagnostic suggests a typed literal or a `do` block. | Documented |
| `E-OPT-1` | A value that may be `none` where `none` is not accepted, or an operand that may be `none` of an arithmetic operation, an ordering, `not`, a prefix `-`, `+` on strings, a compound assignment, or a step that `.` or `[…]` reads, after `?.` too: the message of `.` proposes `?.`. | Documented |
| `E-OPT-2` | The literal `none` where `none` is not accepted. | Documented |
| `E-OPT-3` | `?.` after a value that is not an optional by its type, narrowing included: never `none`, or always (`None`), the step of a chain before a second `?.` included. | Documented |
| `E-OPT-6` | `??` after a value that is not an optional by its type, narrowing included: never `none`, or always (`None`). | Documented |
| `E-OPT-9` | `Void?` or `Never?`. | Documented |
| `E-RNG-2` | A noninteger bound in a range value. | Legacy |
| `E-RNG-3` | A range without a start as the iterable of a `for`. | Decided |
| `E-STR-7` | `+` between a string and a value that is not a string. | Documented |
| `E-STR-11` | An interpolated expression without a value. | Documented |
| `E-STR-12` | A printed expression has no printable value, for example a function. | Documented |
| `E-TEST-1` | An export or an executable top-level statement occurs in a test file. | Level 1 |
| `E-TUP-1` | `()` used as a value, or a tuple type of fewer than two items: `Tuple<Integer>`. | Documented |
| `E-TUP-2` | An index of a tuple that is not an integer literal. | Documented |
| `E-TUP-3` | An index of a tuple that is negative or past its last item. | Documented |
| `E-TUP-4` | `pair.0`: the parser asks for `pair[0]`. | Parser |
| `E-TUP-5` | Values separated by commas outside parentheses: `let pair = 1, 2`. | New |
| `E-TYPE-1` | A value whose type is not the written one: declaration, assignment, argument, result, `return`, a field given by a spread. The source of a spread or the target of an update that is not an object, a tuple included. An empty or anonymous enumeration or named union. A binding on a member without data. | Documented |
| `E-WHEN-1` | A `when` leaves a possible value unhandled. | Documented |
| `E-WHEN-3` | A pattern cannot match the subject of a `when`, or the expression in pattern position has no pattern form. | Documented |
| `E-WHEN-4` | A guard after a pattern. | Parser |
| `E-WHEN-5` | A tuple pattern, in a `when` or after `is`. | Documented |
| `E-WHEN-6` | A binding on `else`. | Parser |
| `E-WHEN-7` | A `when` without a subject. | Parser |
| `E-WHEN-8` | An `else` before another branch. | Documented |
| `EF004` | An update would break the type of the original argument that a generic function must return. | Level 2 |
| `EF020` | A type after `throws` that is not errors only. | Documented |
| `EF030` | A place passed as an argument overlaps the collection a method changes. | Documented |
| `EFF001` | Overlapping accesses would invalidate a place during an operation. | Level 1 |
| `EFF007` | A mutating method needs a writable receiver. | Level 1 |
| `EFF013` | A write to a namespace member comes from outside its declaring file. | Level 2 |
| `EFF020` | A function with an inferred result (expression body, no written result), or with inferred errors that are not none (expression body, no `throws`), that calls itself, directly or through other functions, at its name. | Documented |
| `FN001` | A lambda introduces a function without `function`. | Level 2 |
| `FN011` | A function with a result type whose end, or a `return`, gives no value. | Documented |
| `FN012` | A function of type `Never` whose end can be reached, or that holds a `return`. | Documented |
| `FN013` | `return` with a value in a function without a written result type. | Documented |
| `FN020` | A parameter default reads that parameter or a later one. | Legacy |
| `FN021` | A positional argument follows a named one. | Legacy |
| `FN022` | A parameter receives two arguments in the same call. | Legacy |
| `FN023` | A named argument refers to an unknown parameter. | Legacy |
| `FN024` | A required parameter has no argument. | Documented |
| `FN025` | A call with more arguments than parameters, a method of a float included. | Documented |
| `FN026` | A variadic parameter is supplied by name or bound with `with`. | Level 2 |
| `FN027` | A call through a function value uses a named argument. | Level 2 |
| `FN028` | A variadic parameter is out of position, has a default or uses a binding pattern. | Level 2 |
| `FN029` | A spread has the wrong source or no collection or variadic parameter to receive its items. | Level 2 |
| `FN030` | A function type declares a default. | Level 2 |
| `FN040` | A `self` parameter is misplaced, variadic or has a default. | Level 2 |
| `FN041` | A method annotates `self` with an explicit type. | Level 2 |
| `FN042` | A method is declared on an anonymous object. | Level 2 |
| `FN043` | A method name needs its receiver or type qualifier. | Level 2 |
| `FN061` | A parameter without a type. | Documented |
| `FN062` | A lambda gives more parameters than the expected function type. | Level 2 |
| `FN064` | A call of a value that is not a function, or of a built-in property or constant: `items.length()`, `Float.nan()`. | New |
| `FN070` | An assignment would change a captured value. | Level 2 |
| `FN090` | A step after the first in a `then` chain cannot take a single argument. | Level 2 |
| `FN091` | The previous step returns a type that the next step cannot accept. | Level 2 |
| `FN093` | A step index or slice selects an empty or out-of-bounds part of a composition. | Level 2 |
| `FN095` | A step or slice needs a known composition chain. | Level 2 |
| `FN100` | A partial application supplies an argument without its name. | Level 2 |
| `FN102` | A previously bound argument is supplied again. | Level 2 |
| `FN110` | A named function definition needs a runtime value. Use `let` to store the result. | Level 2 |
| `GN006` | A generic declaration or application mixes up the kind of parameter, argument or declaration. | Level 2 |
| `GN007` | An application has the wrong number of arguments or targets a declaration without generic parameters. | Level 2 |
| `GN008` | A compile-time value argument cannot be read as a constant. | Level 2 |
| `GN010` | The argument does not satisfy its constraint. | Level 2 |
| `GN011` | More than one alternative of a constraint accepts the argument. | Level 2 |
| `GN013` | A required method is missing or has an incompatible signature. | Level 2 |
| `GN014` | Different occurrences of a parameter infer conflicting types. | Level 2 |
| `GN015` | The application leaves a parameter undetermined. | Level 2 |
| `GN016` | The generic body requires an operation that its unconstrained parameter cannot promise. | Level 2 |
| `GN019` | A type describing method requirements is used as a value type. | Level 2 |
| `GN030` | A generic function would escape the declaration or callback positions where its parameters can be resolved. | Level 2 |
| `MOD004` | A declaration conflicts with the file name reserved for its export. | Level 2 |
| `MOD005` | A module has no export, a file has several or a configuration lacks an exported value. | Level 2 |
| `MOD006` | A statement appears in a scope that accepts only declarations. | Level 2 |
| `MOD007` | A module initializer depends on itself, directly or through other values or calls. | Level 2 |
| `MOD008` | An error escapes a module initializer. | Level 2 |
| `MOD009` | A private namespace name is declared or accessed outside its permitted scope. | Level 2 |
| `MOD014` | A test occurs outside the top level or namespace of a test file. | Level 1 |
| `MOD015` | An application lacks an entry function or an entry has an invalid signature. | Level 2 |
| `MOD019` | A declaration, parameter, alias or export uses a reserved namespace name. | Level 2 |
| `MOD020` | A program names [a part of the standard library that its target lacks](platform.md#what-a-target-lacks). | Level 7 |
| `TEST001` | A test name must be a string literal. | Level 1 |
| `TEST002` | A namespace contains two tests with the same name. | Level 1 |
| `TF001` | Type function evaluation exhausts its depth allowance. | Level 2 |
| `TF007` | No branch of a type function selects a result for the given argument. | Level 2 |
| `TF010` | A key set contains an invalid path, a repeated field or a field absent from its subject. | Level 2 |
| `TF021` | A built-in type function receives an incompatible subject. | Level 2 |
| `TF024` | `Required` would remove the only alternative of a field of type `None`. | Level 2 |
| `TF026` | `Parameters` needs a name for each parameter. | Level 2 |
| `TF028` | A string transformation receives an alternative outside its string domain. | Level 2 |
| `TY007` | An unknown type, a value name in type position, or a built-in array or optional type missing its single item type. | Documented |
| `TY008` | A type or namespace appears in a value position or a value appears where a type is required. | Level 2 |
| `TY040` | Two remaining alternatives of a written or inferred union cannot be distinguished. The message explains why and suggests a named union. | Documented |
| `TY041` | A store into an object union matches more than one alternative. | Level 1 |
| `TY051` | Two members of a named union declare the same literal value. | Level 1 |
| `TY052` | An object-bearing member needs braces. | Legacy |
| `TY053` | A member carrying other data needs parentheses. | Legacy |
| `TY054` | A member without data takes neither braces nor parentheses. | Legacy |
| `TY081` | Only some members have explicit values. | Legacy |
| `TY082` | Two members have the same integer value. | Legacy |
| `TY083` | A member value is negative or is not an integer literal. | Legacy |
| `TY084` | A member has no expected enumeration, is unknown or lacks its qualifier in a pattern. | Legacy, extended |
| `TY085` | An ordering on an enumeration. The message proposes `Integer(value)`. | Legacy |
| `TY090` | A repeated or malformed flag, or an empty group in a declaration. | Legacy |
| `TY091` | A Fields declaration with more than 128 leaves. | Legacy |
| `TY092` | A flag or group absent from the Fields type. | Legacy |
| `TY100` | A type spread needs an object type. | Level 2 |
| `TY101` | Two declarations of a field in a type spread disagree. | Level 2 |
| `TY110` | A type difference would have to split an indivisible alternative. | Level 2 |
| `TY111` | A type difference tries to remove an alternative absent from the source. | Level 2 |
| `W-BOOL-1` | A condition of `if`, `while`, `assert`, `where` or `ensures` that the facts decide, a literal `true` or `false` included ([section 5.2](#52-facts-in-branches)). | Documented |
| `W-CMP-1` | An `is` test that the type of its subject decides as always true: `is not none` on a value that is never `none`, `is none` on a `None`, `count is not "yes"` on an integer, `flag is true \| false`. | Documented |
| `W-DECL-1` | A declaration hides a name from the prelude. | Level 2 |
| `W-DECL-2` | A parameter or a local value never read, unless its name starts with `_` or it is the error of a handler. A top-level value is a module value, never reported. | Documented |
| `W-DO-1` | A value computed without effect, then dropped: an expression statement, or the end of a block whose value is dropped. | Documented |
| `W-DO-2` | The first statement of a block after one that never completes by its kind: it never runs. | Documented |
| `W-ERR-1` | `try` on code that cannot fail. | Documented |
| `W-ERR-2` | `catch` on code that cannot fail. | Documented |
| `W-ERR-4` | The type of the subject already guarantees `is Error`. | Level 1 |
| `W-LOOP-1` | `break` with a value in a `loop` used as a statement: the value is computed, then dropped. | Documented |
| `W-OBJ-1` | A declaration or a field that writes its type, then a literal that writes it again: `let origin: Point = Point { … }`. | Documented |
| `W-WHEN-1` | Earlier branches cover every alternative of this branch. | Documented |
| `W-WHEN-2` | Earlier branches cover the whole type before `else`. | Documented, extended to integers |
| `WCL001` | The destination of a list literal supplies its collection type and makes a `.from` wrapper redundant. | Level 1 |
| `WFN002` | A destructured parameter repeats the shape of an inline record type. Put the annotations in the pattern. | Level 2 |

"Documented" means the code of the previous implementation's registry, for a condition the documentation states. The parser reports the lexical codes (`E-LEX-*`, `E-NUM-1` to `E-NUM-5`, `E-STR-1` to `E-STR-6`, `E-STR-13`, `E-STR-14`, `E-DECL-8`) itself.

## 5. Level 1

### Scope of level 1

Three decisions define which calls, membership tests and numbers belong to level 1.

- **Direct calls** include named arguments and defaults. Evaluate written arguments once in source order, then missing defaults in parameter order, then the preconditions. A default can use earlier parameters. A supplied argument skips its default. [Section 7](#7-level-2) extends calls to function values and user methods.
- **Membership** uses the right operand. Ranges, `Fields` and arrays belong to level 1. `score is in passing` reads a range. `score is in 0..60` matches a pattern, and [leaving out `in`](../packages/checker/tests/cases/ranges/without-in.fa) gives `E-CMP-5`. Level 2 extends membership to sets and map keys. Pools and columnars follow at level 7. A string search uses `includes`.
- **Numbers** include both arbitrary precision integers and percentages. `12n + BigInt(5)` must stay exact and `Integer(big)` checks the destination bounds. The percentage in `40.0 * 50%` represents a fraction and gives the float `20.0`. Adding `20% + 30%` gives a percentage. `Float(50%)` explicitly reads the fraction.

The [level record](tasks/Implement%20language%20level%201.md) links each group to the programs that exercise it.

### 5.1 Sized and ranged integers

The documentation is [numbers](../documentation/values/numbers.md): "Integers", "Integer types are ranges", "Minimum and maximum values", "Ranges through arithmetic" and "Overflow".

**Accepted.**

| Construct | Rule |
| --- | --- |
| `Int8`, `Int16`, `Int32`, `Int64`, `Int128`, `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128` | As the type of a value, a parameter or a result. |
| `Integer where condition`, and the same on a sized type | The condition compares `self` with integer constants inside the range of the type. At least one integer meets it. |
| A value where an integer type is expected | Accepted when its interval (section 2.3) is inside the range of the type. A literal is accepted when its value is. |
| Arithmetic where an integer type is expected | Its exact result is checked against that type: an interval inside the range has no check, one entirely outside is an error, any other is checked at run time. |
| Arithmetic without an expected type | The result has the base type of its operands: the one whose range contains the others. The operands are the values of the whole expression, so `a + b + c` takes the base type of `a`, `b` and `c`. A literal operand adapts to the other operands and contributes its exact value; an expression made of literals only gives an `Integer`. |
| An operand of another arithmetic operation, a printed value, a part of a template, a dropped value, the result of a comparator in each of its branches | An intermediate result uses `Integer` for ordinary operands and the wide rules below for explicit wide types. |
| Comparisons | Between any two integers, on their exact values. |
| An `if` used as a value without an expected type | A literal branch adapts to the other branches. Overlapping ranges require one to contain the other ([section 5.20](#520-unions)). |

**[Conditions](../packages/checker/src/refinements.rs).** The checker reads the condition as a [set of integers](../packages/checker/src/integer_set.rs) when it reads the type. A comparison, a chain, a range, alternatives, `and`, `or` and `not` each give a set. One run of integers is a `Type::Integer`. Several runs are the union of disjoint ranges of the same base type that [section 5.20](#520-unions) already handles, so `Integer where self != 0` needs nothing in the IR or in the engines. Two conditions with the same integers are the same type, and no condition is left at run time.

- **[Proof of a value](../packages/checker/src/integer_unions.rs).** The interval of a value can cross a gap between two ranges. The checker then supposes the value in this gap: the store is accepted when that contradicts the type of the value, its interval or the answer of an earlier test. So `if n < 0 or n > 9` proves `Integer where self is not in 0..=9`, with no rule of its own. Several tests can each exclude a part of the gap, like `n != 3 and n != 4`: the answers known are read again as long as one of them narrows the value.
- **Arithmetic.** A result that goes to several ranges is checked against the range that holds them all, then compared with each one like any other value.
- **Names.** Messages, stops and `@typeToString` write the shortest condition: `self >= 0`, `self != 0`, `self is not in 3..=5 | 8`. A type inside another one is in parentheses, so that a printed type can be written back.
- **Former bounds.** `Integer<min = 1, max = 12>` gives `E-NUM-13`, whose message contains the new type.

**[Integer constants](../packages/checker/src/constants.rs).** Limits of conditions and inline array capacities accept integer literals, the integer properties `minValue`, `maxValue` and `Integer.jsMaxSafeInteger`, parentheses, unary minus and the operators `+`, `-`, `*`, `//`, `%%` and `**`. The checker reads only these forms. A local, call, branch or block remains a runtime expression even if its interval has just one value. A zero divisor, negative exponent or overflowing intermediate invalidates the constant.

The calculation uses the same [arithmetic](../packages/checker/src/intervals.rs) and intermediate widths as a value expression. The final result must fit the declared base or the capacity limit. This gives [`JsInteger`](../conformance/level-1/integers/constant-bounds.fa) identical bounds on both targets while `Integer.minValue` and `Integer.maxValue` follow the target.

**Conversions.** `Int8(value)` and the other integer types accept an integer with a proof that it fits. A partial overlap with the destination interval requires handling `ArithmeticError`. A disjoint interval produces `E-NUM-10`.

**[Explicit arithmetic methods](../conformance/level-1/integer-policies/).** The `wrapping`, `saturating` and `checked` methods keep the receiver's type and any refinement. `Add`, `Sub` and `Mul` accept an argument of that type. `Pow` accepts any fixed integer and uses the ordinary nonnegative exponent proof, including a possible `ArithmeticError`. Each `checked` call declares `ArithmeticError` for overflow even when its arguments are known. This makes its signature independent of local constant propagation. A checked operation produces an optional result internally. Its fallback throws the error, so the two operands are evaluated once, in source order. The plain JavaScript `Integer` uses 64-bit bounds for `wrapping` and `saturating`, then enforces the safe range. These checks are independent of the build profile.

**[Big integers](../conformance/level-1/big-integers/).** The checker retains each `n` literal at full precision. An unsuffixed integer literal adapts to a `BigInt` destination or operand. A constant with an integer type, including `Int64.maxValue`, needs an explicit conversion. The same divisor and exponent guards apply. `BigInt(value)` preserves the known interval of a bounded integer. In the other direction the ordinary conversion rule above applies.

The [interval model](../packages/checker/src/big_integers.rs) tracks each literal from `Int128.minValue` through `UInt128.maxValue` exactly. Beyond those limits a lower tail means every smaller value and an upper tail every larger value. Arithmetic on a tail gives the whole unknown interval, keeping sign and bounds proofs conservative. Pattern matching compares the full literals, including when two of them fall in the same tail.

**Rounding a float to an integer.** Every built-in integer type provides `round`, `floor`, `ceil` and `truncate`. The checker folds a finite literal or an immutable binding initialized from one, keeping a singleton interval. A rounded literal outside the destination produces `E-NUM-10`. A dynamic operand is evaluated once. Its rounded value must be at least the minimum and strictly below the exclusive upper bound. These two limits are exact in binary64, even at 2^128. This ordered comparison rejects NaN and infinities. The failure path uses the original argument to report an out-of-range or non-finite value in `ArithmeticError`. The [driver tests](../packages/driver/tests/overflow.rs) cover both targets and overflow policies.

**Wide integers.** Integer constants, bounds, offsets and differences use a signed 256-bit value from `ethnum`. A product or power too large for it saturates only during analysis, beyond every possible destination. An `Int64` wins over `Integer` on both targets. Intermediate calculations use `Int64` with that explicit type, `Int128` with `UInt64` or `Int128`, and `UInt128` with `UInt128`. An explicit wide destination supplies context to nested arithmetic. A wide value entering `Integer` must fit its target range by the usual proofs, including when read from an array. An entire `Array<Int64>` and an `Array<Integer>` remain distinct even on native targets.

**The checked program.** `Type::Integer` holds the range of the type and the name that a stop prints, written as the documentation writes the type: `Int8`, `Integer where self is in 0..=200`. Two integer types are the same type when they have the same base and the same range. The type of an arithmetic expression is the type its result is checked against. The lowering gives each local the range of its type and each check the name of the type of its expression.

**Decided for this slice.** Decided by Fable on 2026-12-20.

- **An ordinary intermediate result is checked against the `Integer` of the target.** The documentation says that an intermediate result only has to fit in an `Int64`. On JavaScript a number is exact up to 2^53 − 1 only, so the product of two `Int32` is checked against that bound and stops with the name `Integer`.
- **An invalid condition gives `E-NUM-13`.** This includes a condition that no integer meets, an empty range among several and a constant outside the type. An empty set computed from a generic parameter becomes [`Never`](../conformance/level-2/generics/empty-ranges.fa).
- **A guard proves a range.** The [facts of the true branch](#52-facts-in-branches) justify a store such as `if a >= 0 and a <= 255 { let positive: UInt8 = a }`.
- **A value that goes to no place of its own uses the exact result.** The documentation says it of a comparison. A printed value, a part of a template and a dropped value are the same case: `console.log(a + b)` with two `Int8` writes 200 and does not stop, because no `Int8` receives the sum. Only a value that gets a name, a parameter or a result has a type to fit.
- **The base type comes from every value of the expression.** `a + b + c` with an `Int8`, a `UInt8` and an `Int16` is an `Int16`: the intermediate results are exact, so only the type of the whole expression is chosen. Folding from the left would refuse it at `a + b`.
- **Only a literal branch adapts in an `if`**, as the documentation says: `if ready { 1 + 1 } else { level }` with `level: Int8` gives `Integer` since [section 5.20](#520-unions).
- **A condition that every value meets is not part of the type.** `Int16 where self >= -32768` is `Int16`, and a stop prints it so.
- **A bound outside ±(2^53 − 1) on `Integer` is `E-NUM-19`** on JavaScript, and accepted for native code.
- **The message for an uncertain store** suggests a narrowing test. An explicit conversion such as `Int8(c)` checks the value and can fail with `ArithmeticError`.

The [diagnostic table](#4-diagnostics) lists the numeric codes. A join of overlapping integer branches now takes the containing type or reports `TY040`. This replaces the earlier `E-IF-2`.

### 5.2 Facts in branches

The design is [section 6](#6-facts-and-contracts), sections 6.1 to 6.4 and 6.6, on intervals. The documentation is [range analysis](../documentation/values/numbers.md#range-analysis) (rules 1, 2 and 5) and [narrowing](../documentation/control-flow/conditionals.md#narrowing).

**Accepted.**

| Construct | Facts |
| --- | --- |
| `let`, `mutable`, an assignment | The place names the value written ([section 6.4](#64-the-flow-in-a-body)), with the interval of the value's own type: `let y: Integer = x` keeps the interval of `x`. |
| A comparison of two integers or two Booleans | Its bounds. A chain `0 <= x <= 9` is the `and` of its comparisons, and an operand after the second is checked with the comparisons before it true. |
| A `Boolean` local | The bound “it is 1”. |
| `not`, `and`, `or` | The tree of their conditions. The right side of `and` is checked with the left side true, the one of `or` with it false. |
| `if`, `else if`, `else` | Each block starts with the facts of its condition; their ends are joined. |
| `return`, `break`, `continue`, a `loop` without `break` | The code after is never reached. |
| `while`, `loop`, `for` | [Section 5.3](#53-facts-in-loops). |
| A condition of `if` or `while` that the facts decide, a literal included | `W-BOOL-1`, “This condition is always false: remove the test”. A condition with an effect is told “only its effects matter”: removing it would remove what it runs. |

**Decided for this slice.**

- **A literal is a condition like another.** A Boolean that is neither a comparison nor a `not`, `and` or `or` says that its value is 1: a literal has the interval of its value, so the facts decide it, and a call has no place, so it says nothing. The block of `if false`, the code after `assert false` and the code after a `while true` without `break` are never reached, and `not true` warns like `false`.
- **A write in an operand of `and` or `or` can lose a bound.** The facts of the two outcomes are read on the facts that follow the whole chain, where the ways that skip the operand have joined: after `ready and (if other { value = 1; true } else { return })`, the body knows `value` by the join of 1 and its earlier value. No program met needs more.
- **A Boolean declared from a condition keeps its interval only**: `let ready = x > 0` says nothing about `x` when `ready` is tested. The relation is a fact between two places, which comes with the relations.
- **A `while` that is always true still completes** for the rule of dead code, as in [section 2.4](#24-decided-for-level-0): the statements after it are kept. The facts after it are those of its `break`s, and the code after it is never reached when it has none.
- **Code that is never reached is checked like any other code.** After `if i >= 10 { return }` on an `i` known to be at least 10, the rest is never reached and still reports a value that does not fit. The warning on the condition names the cause. Taking every proof as made in such code would be the other reading; it waits for a program that needs it.

A [remembered test](#59-a-test-that-the-facts-remember) keeps `divisor != 0` even when zero lies in the middle of the interval. The relations between two places are [section 5.5](#55-relations).

### 5.3 Facts in loops

The design is [section 6.5](#65-loops), on intervals. The documentation is [range analysis](../documentation/values/numbers.md#range-analysis) (rule 4) and [joins and loops](../documentation/functions/contracts.md#joins-and-loops).

**Accepted.**

| Construct | Facts |
| --- | --- |
| The start of a `while`, `loop` or `for` | Each end of an interval keeps its bound on entry if it holds at the end of the body and at every `continue`. Otherwise it takes the bound of its type. |
| The body of a `while` | The facts at the start, with the condition true. |
| The body of a [`for`](#510-for-over-a-range) | The counter is within the bounds. Every way back advances it by one. |
| After the loop | The join of every `break`, the false condition of a `while` or a bounded `for`, and the end of the last included round. A way never reached does not count. |

With `mutable i = 0` and `while i < 10 { i += 1 }`, the first round loses `i <= 0`. The body keeps `0 <= i <= 9`, so the addition needs no check. After the loop the checker knows `i >= 10`. In `loop { i += 1 }`, the addition can wrap once the upper bound is lost, so the next round loses `i >= 0` too.

**Decided for this slice.** A place is rewritten when a way back leaves it with another value, or another constant, than at the start: `i += 1` then `i -= 1` rewrites nothing. A value read before the loop keeps everything known of it, since the loop gives the place another value ([section 6.3](#63-what-an-expression-gives)).

**The checked program.** Its shape stays the same. Only the final pass gives the locals, the statements and the checks on arithmetic.

### 5.4 `assert`

The design is the use of **learn** in [section 6.2](#62-four-operations). The documentation is [stops](../documentation/values/errors.md#stops) ("`assert` is always evaluated, in every build… After it, the rest of the block knows that its condition is true, like after an early exit") and [narrowing](../documentation/control-flow/conditionals.md#narrowing).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `assert condition` | A statement. Its condition is a `Boolean` (`E-BOOL-1` otherwise). It has an effect, since it can stop, and it completes. |
| The code after it | Starts with the facts of its condition true, as after `if not condition { return }`. Inside a block, only the rest of that block. |
| A condition that the facts decide, a literal included | `W-BOOL-1` through the path of `if` and `while`: “This condition is always true: remove the `assert`”, or “… always false: the program always stops here”. When it is always false, the code after it is never reached ([section 6.4](#64-the-flow-in-a-body)). |
| `assert` used as a value | `E-DECL-9` because a statement yields no value. |

**The checked program.** `Statement::Assert` holds the checked condition, its original spelling and the span of the statement, whose first character is the place of the stop. The [lowering](lowering.md#4-statements) evaluates the condition once and stops with `assertion failed` when it is false.

**Decided for this slice.**

- **An `assert` is a statement, never the value of a block.** A block that ends with one has no value, like a block that ends with a `while`.
- **An `assert` that always fails still completes for the rule of dead code** ([section 1](#1-the-checked-program), rule 4), like an `if` whose condition the facts decide: the statements after it are kept and checked as code that is never reached. Only the statements that never complete by their kind (`return`, `break`, …) remove what follows.

#### Test declarations

`check_file` recognizes `*.test.fa`. The ordinary `check` entry checks a standalone program. A test file allows top-level values, functions and types alongside [tests](../documentation/architecture/testing.md#writing-a-test) and nested namespace groups. An export or an executable top-level statement gets `E-TEST-1`. A test in a block or an ordinary program gets `MOD014`. A name must be a string literal (`TEST001`), unique in its namespace (`TEST002`, pointing at both names).

The checker visits the initializers once. Each test starts from a copy of the locals and facts at their end, with its own scope, and can propagate errors. It becomes a checked body with the initializers followed by the test statements. The checker keeps the declaration span, qualified name and mode (`test`, `test skip`, `test only`) of every test. Selection happens after checking. Namespace helpers and neighboring modules use the [same lookup rules as a program](#71-files-and-startup). `await` and `@test` require levels 5 and 7 respectively.

### 5.5 Relations

The design is [section 6](#6-facts-and-contracts): 6.1, 6.3, 6.5, 6.6 and 6.9, for bounds between values. The documentation is [what the compiler proves](../documentation/functions/contracts.md#what-the-compiler-proves) ("Comparisons", "Joins and loops") and [range analysis](../documentation/values/numbers.md#range-analysis).

**Accepted.**

| Construct | Facts |
| --- | --- |
| A comparison of two values, each plus a constant | `i + 1 < n` gives `i − n <= −2` on the values read. A side without an exact offset counts by its interval. |
| `i`, `i + c`, `c + i`, `i - c`, whose operation has no check | The value of `i` with the corresponding offset. An operation that may overflow gives its type only. |
| `let j = i + 1`, `j = i + 1`, `i += 1`, exact | The destination names the value read with 1 added to its offset. No bound is stored. |
| A chain `a < b`, `b < c` | A search from `a` gives `a − c <= −2`. Learning a bound tightens intervals along the chain in both directions. |
| A chain back to its start below zero (`x < x`, `a < b < a`) | The code is never reached. |
| The join of two ways | Keep shared values and join their stated bounds. A place whose value or offset differs gets a new value with the interval covering both ways. |
| A loop | Each place rewritten on a way back gets a fresh value at the start. Drop each interval end or candidate bound that weakens on a way back. |

With `mutable i = 0` and `while i < n { i += 1 }` on `n: Integer where self >= 0`, the way back keeps `i − n <= 0`, which the entrance knew from `i == 0` and `n >= 0`. After the loop the checker knows `i == n`.

**The checked program.** Its shape stays the same. Only the checks on arithmetic and the conditions decided change.

**Decided for this slice.**

- **A read keeps its value across a write.** After `let j = i + 1`, a write of `i` leaves every bound of `j` in place. A value known on only one way disappears at a join. An operand that read it still has the interval it read.
- **Only stated bounds are stored.** Keep the tightest statement for each ordered pair when it improves on the intervals. A question takes the tighter of the shortest chain and the bound through zero given by the intervals.
- **A constant is an operand whose interval is one value**, a literal or a place known exactly: with `k == 5`, `i + k` is `i` plus 5.
- **A join keeps matching statements as written.** For a statement missing or different on one way, keep the larger of the two tightest bounds. A new value is bound to the two values that its place named, then, for what this does not prove, to each other place linked on either way, including by a copy. Two unrelated assignments of 1 on one way and 2 on the other give two intervals from 1 to 2 without an equality.
- **A loop remembers candidates by place.** A chain at the entrance or on a way back makes a pair a candidate. Each pass restores the entrance bound for every candidate of a rewritten place still kept, even when it follows from the entrance intervals alone. A new rewrite or candidate calls for another pass, as does a drop.

### 5.6 `where`

The design is [section 6.7](#67-contracts). The documentation is [before a call](../documentation/functions/contracts.md#before-a-call), [writing a contract](../documentation/functions/contracts.md#writing-a-contract) and [what the compiler proves](../documentation/functions/contracts.md#what-the-compiler-proves).

**Accepted.**

| Construct | Rule |
| --- | --- |
| A `where` on a function of the file | Read its condition like that of an `assert`, with the parameters in scope. Each clause starts with the facts of the earlier ones true. The body starts where the last clause ended. |
| A condition | Integer and Boolean parameters and literals, tests of optional parameters against `none` ([section 5.16](#516-narrowing-and-)), comparisons and chains, parentheses, `not`, `and`, `or` and one constant offset per integer term. A construct outside this language gets `E-CONTRACT-2`. |
| `i + 1`, `1 + i`, `i - 1` in a clause | The offset is exact even beyond the bounds of `Integer`. In executable code [section 5.5](#55-relations) applies. |
| A clause the facts decide | `W-BOOL-1` advises removing a redundant clause or tells that no call can satisfy it. A parameter read only by a clause counts as used. |
| A call, recursive calls included | After checking the arguments, replace each parameter in each condition by the value read for its argument. The clause holds if its false outcome is never reached. Otherwise `E-CONTRACT-1` quotes the clause at the call and distinguishes a false clause from a missing proof. |

With `length: Integer where self >= 0`, the test `i < length - 1` proves `where i + 1 < length`. The subtraction in the test fits. The clause gives the body `i − length <= −2`, so its addition `i + 1` fits too.

**The checked program.** A clause leaves no expression or statement. The [lowering example](../packages/lowering/tests/programs/where.ir) shows the addition without a stop.

**Decided for this slice.** The signature keeps the body with its parameters declared and its clauses learned. Checking the function starts from a copy. At a call the offset of an argument adds to the offset in the clause. An argument without a value in the facts contributes its interval alone. A Boolean comparison is a remembered test ([section 5.9](#59-a-test-that-the-facts-remember)). A later argument that writes a place leaves the earlier read intact.

**Proof limits.** A recorded disjunction proves a repeated clause in the same order. Reordering its terms can lose the proof ([section 5.9](#59-a-test-that-the-facts-remember)). The [condition language](contracts.md) now includes stored functions and stable public paths from parameters. Static constants and additional patterns remain later work.

### 5.7 `ensures`

The design is [section 6.7](#67-contracts), the mirror of [section 5.6](#56-where). The documentation is [after a call](../documentation/functions/contracts.md#after-a-call), [signatures](../documentation/functions/contracts.md#signatures) and [what the compiler proves](../documentation/functions/contracts.md#what-the-compiler-proves).

**Accepted.**

| Construct | Rule |
| --- | --- |
| An `ensures` on a function of the file | Read after the `where` clauses, in a copy of the body of the signature where `result` is declared after the parameters with the written result type. Each clause knows the `where` clauses and the earlier `ensures`. The copy is dropped: the body of the function does not see `result`. A parameter read only by an `ensures` counts as used. |
| A condition | The language of [section 5.6](#56-where), including tests of an optional `result` or parameter against `none`. |
| A clause the facts decide | `W-BOOL-1` advises removing a redundant clause or tells that no return can satisfy it. |
| A value that the function returns | The value of a `return`, the final expression, and each arm of an `if` that is itself returned. Each guarantee is proved with the parameters for themselves and the value for `result`. The `if` proves nothing itself. Otherwise `E-CONTRACT-3` at that value. |
| A `return` without value, the end of a body without value | When the function has no result value, each guarantee is proved there, when that point is reached. |
| A call | After the `where` clauses are proved, the value of the call is a new value of the caller, known by its result type, when the function has guarantees and returns an integer, a Boolean or an optional. Each guarantee is learned with the sides of the arguments and that value. A value named by the call keeps what was learned. |

With `maximum` of the documentation, `let count: Integer where self >= 0 = maximum(0, input)` needs no check: the call learns `result >= 0`.

**The checked program.** Its shape stays the same. A guarantee leaves no expression or statement. The [lowering example](../packages/lowering/tests/programs/ensures.ir) shows the addition after the call without a stop.

**Decided for this slice.**

- **`result` exists only where the documentation gives it.** An `ensures` that names `result` on a function without a written result type, or with `Void`, gets `E-DECL-1`: no `result` is declared. A parameter named `result` on a function with an `ensures` gets `E-DECL-2`, with or without a result value, and a local of the body can still take the name.
- **The expected type carries the leaf.** `Wants::Result` is the expected type of a returned value: an `if` hands it to its arms, a block to its last expression, and any other expression proves the guarantees once it has its type. A value with a type error proves nothing more.
- **The messages mirror `E-CONTRACT-1`.** “This return does not prove `ensures result >= 0`, which `natural` guarantees: test it first or `assert` it”, and “This return breaks …: it is always false here”. The end of a body without value points at its closing brace.
- **A call that guarantees nothing makes no value**, and a call of a function whose result is inferred learns its guarantees about the arguments only: it has no `result`.

**Proof limits.** Forwarding `ensures result == a or result == b` uses the recorded order of the alternatives. A stored function carries its guarantees with its signature. [Section 8](#contracts-over-changes) covers `old`, `new` and `mutates`.

### 5.8 `predicate`

The design is [section 6.7](#67-contracts). The documentation is [predicates](../documentation/functions/contracts.md#predicates), [conditions](../documentation/functions/contracts.md#conditions) and [integer offsets](../documentation/functions/contracts.md#integer-offsets).

**Accepted.**

| Construct | Rule |
| --- | --- |
| A `predicate` of the file | A function with typed parameters, a `Boolean` result and one condition for its body. The signature keeps that condition over the values of the parameters. |
| A condition | The language of [section 5.6](#56-where) with direct calls of predicates, including in `where` and `ensures`. A construct outside it gets `E-CONTRACT-2`, a non-Boolean body `E-BOOL-1`. |
| An offset in a predicate | The operation runs and must fit. An earlier test can prove it exact. Otherwise the operation gets `E-CONTRACT-4`. |
| A call in code | Evaluate each argument once. Substitute its side in the condition. Both outcomes give the same facts as the condition written in place. Only the arguments can have effects. |
| A call in a clause | Substitute the same way. An offset is exact, but the argument must still fit its parameter type: `E-NUM-14` advises to state its range in an earlier `where`. A parameter can pass through unchanged. An optional can go only to an optional parameter, even after a test proves it present. |
| A cycle | Each predicate that calls itself directly or through another predicate gets `E-CONTRACT-5` at its name. |

With `length: Integer where self >= 0`, the body `i >= 0 and i < length - 1` of `hasNext` proves the subtraction exact. On the true branch of `hasNext(length, i)`, the caller can add one to `i` and prove `isPosition(length, i + 1)`. Writing `i + 1 < length` in the predicate would require the addition to fit before the comparison.

**The checked program.** The [lowering example](../packages/lowering/tests/programs/predicate.ir) shows the functions in file order, one call of the predicate in the test and an addition without a stop. The clause leaves no call.

**Decided for this slice.** Reserve the function numbers in file order and read the predicate signatures first. Check each body once, as early as the first call that needs its condition or inferred result. A loop rehearsal can be that first caller. A call of a predicate nests its condition in the caller, one level for each of its tests and combinations, whether its predicate was checked earlier or not: a chain of predicates stays within the depth that the facts walk, and a predicate that calls another twice cannot double its condition at each step. The call that passes the limit gets `E-LIMIT-1` (Decided by Fable on 2026-12-20: 18 predicates that each call the one before twice took all the memory of the checker).

**Predicate arguments.** A Boolean expression passed within a clause or predicate contributes only its interval. A Boolean passed in ordinary code can name a [remembered test](#59-a-test-that-the-facts-remember). Generic and exported predicates publish the same conditions as ordinary predicates.

### 5.9 A test that the facts remember

The design is the end of [section 6.1](#61-one-form-of-fact): a test is a Boolean value and its condition. The documentation is [conditions and branches](../documentation/functions/contracts.md#conditions-and-branches) and [calls and writes](../documentation/functions/contracts.md#calls-and-writes).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `let small = i < 10`, `mutable`, an assignment | A Boolean that has a condition (a comparison, `not`, `and`, `or`, a call of a predicate) names a **remembered test**: a value in `0..=1` that is 1 exactly when the condition holds. An equal condition gives the same value. |
| `if small`, `if not small { return }`, `assert small`, `where ok`, `ensures ok` | A bound that newly fixes the value of a remembered test at 1 or 0 goes on with the outcome of its condition: the branch narrows as if the condition were written in place. A test that the facts decide warns `W-BOOL-1` where it is tested. |
| An argument of a call, the value returned | The same side as a `let`: `require(i < 10)` with `ensures condition` teaches `i < 10`, and `check(i < 10)` with `where ready` is proved where `i < 10` is known. |
| The join of an `or` that is true, of an `and` that is false | The outcome remembers the condition with its value fixed. An equal `and` or `or` read later is decided by it: `where a > 0 or b > 0` forwards to a callee that asks the same, `if a > 0 or b > 0` proves it in its block, the `else` of `if a > 0 and b > 0` proves `not (a > 0 and b > 0)`, and a call that learns `ensures result == a or result == b` proves the same guarantee for the value it returns. |
| A write | Nothing is forgotten: the test speaks of values. After `let before = i`, `let small = 0 <= i < 10` and `i = 100`, `if small` narrows `before` and not `i`. |

**The checked program.** Nothing changes. The [lowering example](../packages/lowering/tests/programs/saved_test.ir) shows `value + 1` without a stop under a saved `value < 255`.

**Decided for this slice.**

- **Two conditions are equal** when they have the same shape and, side by side, the same value plus the same constant, or the same literal. The intervals read do not count. A side that is neither, the result of an operation or of a call, makes the condition not remembered, so `x * 2 > 5` saved and `y * 2 > 5` tested share nothing. Grouping counts: `a or (b or c)` is not `(a or b) or c`, and `b > 0 or a > 0` is not `a > 0 or b > 0`.
- **The store.** Each path holds its tests in two maps, by value and by condition, shared by the copies of the facts behind one reference counter and copied when one of them remembers a new test. A join keeps the tests whose values both paths know: those remembered before the split. A value fixed on both paths stays fixed, as any interval does.
- **A test is followed once per bound.** Its condition is read while the test is still open, once for the two outcomes of the bound, and only for the first side of the bound that is such a test. A test fixed through a chain of other bounds, an equality between two Booleans included, is not followed.
- **A weight limits the tests.** A test weighs the size of its condition plus the weights of the remembered tests that it reads. A test heavier than `MAXIMUM_DEPTH` is not remembered: the Boolean is a plain value, without diagnostic. It is the limit that a call of a predicate counts its condition in ([section 5.8](#58-predicate)), so the condition of any accepted call can be remembered (Decided by Fable on 2026-12-20; the engineer measured a limit of 32). Following a test costs what its condition costs written in place: 1,000 saved tests that each read the one before take 3.1 s, 200 take 0.08 s.
- **A signature keeps its numbers.** The value of `result` is drawn right after those of the parameters, before a clause remembers a test, so the values of a signature stay its parameters in order, then `result`. A condition kept by a signature never names a test: a clause and a predicate body read only parameters, `result` and literals, and a call inside them passes its arguments as plain sides.

**Known limits.** A mutable Boolean that a loop rewrites is a new value at the start of the loop, so `while more { …; more = i < n }` narrows nothing. A Boolean fixed through an equality with another Boolean is not followed. A test whose side is no value is not remembered. The documentation drops a saved test at the first write to one of its places; here it speaks of the values, which is more precise and as safe: a place read before the write keeps the narrowing, the written place does not get it.

### 5.10 `for` over a range

The design is [section 6.5](#65-loops). The documentation is [`for`](../documentation/control-flow/loops.md#for) and [iterating over a range](../documentation/values/ranges.md#iterating-over-a-range).

**Accepted.**

| Statement | Rounds |
| --- | --- |
| `for i in low..high { … }` | Count up by one from `low` while `i < high`. |
| `for i in low..=high { … }` | Include `high`. Equal bounds give one round. |
| `for i in low.. { … }` | Count until a `break`, a `return` or an overflow. |
| `for low..high { … }` | Any of the three forms can omit the name. |

**The checked program.** One `Statement::For` holds the local, the range (start, optional end, inclusion and span) and the body. The local has an empty name when the binding is omitted. It also tells whether the body completes: the [lowering](lowering.md#4-statements) advances the counter at the end of the body only then, which keeps the IR free of statements never reached.

**Decided by Fable on 2026-12-20.**

- **Bounds.** Read the start and then the end once, before the first round. Both take any integer type of this level. A reversed range is empty.
- **The variable.** It is an immutable `Integer`, as in the ranges page. The facts give `0 <= count < 10` in `for count in 0..10`, so `mutable total = count` can grow past 9. Assignment gets `E-DECL-3` and an unused name gets `W-DECL-2`.
- **The passes.** The variable is the counter. Join the end of the body and every `continue` before advancing it. The usual loop facts keep `low <= i` and the test gives `i < high`, enough to prove a callee's `where`. A write to `high` leaves the counter below the value read on entry. The new value needs its own proof.
- **The statement.** Keep the `for` intact until lowering. It gives no value. A range without an end completes only through a `break`, as for `loop`.
- **The increment.** Lower to one loop, the one of a `while` on the counter. The counter advances at the end of the body and before each `continue`. A bounded increment needs no check. Leave after the last included value, even at the maximum. An open range uses the ordinary integer overflow stop at the range.
- **Refusals.** A missing start gives `E-RNG-3`. A second name on a range loop gives `E-LOOP-3`. A source outside ranges, arrays, byte sequences and strings must be iterable (`E-LOOP-1`). Level 2 adds destructuring and iteration over maps and sets. Compile-time loops and [parallel loops](../packages/checker/src/parallel.rs) belong to level 7.
- **An empty range.** Check the body as code never reached. There is no written condition to warn about.
- **Rehearsals.** Walk the same code as on the last pass, silently.

**[Stored ranges](../documentation/values/ranges.md#ranges-as-values).** The type `Range` is the record `{ start: Integer?, end: Integer?, includesEnd: Boolean }`. Its fields have the usual rules for reads, copies, equality, stores and updates. Read the bounds in source order. Each must fit in `Integer`. An absent bound contributes `none`. A local of this exact type records a Boolean fact for the presence of its start. Initializers, copies, assignments and writes to the start update this fact. A known missing start gives `E-RNG-3`. If a start may be absent, the [lowering](lowering.md#4-statements) checks before the first round and stops at the range expression when the start is absent. A stored range can end after any round, so the loop joins those exits and the one that skips the body.

**Membership.** `i is in span` and `i is not in span` accept an integer and a stored range. A missing endpoint imposes no constraint. The checked program holds both operands of `InRange` and negates the result of the latter test. A range written in place is a pattern, with the narrowing of [`when`](#517-when): the checked program is the comparisons, without a record. [Array membership](#524-arrays) compares the value with each element. Strings do not support membership.

[Section 5.24](#524-arrays) covers arrays, strings, byte sequences and slices. [Section 7](#7-level-2) covers patterns and additional collections.

### 5.11 `do` blocks and `loop` as a value

The documentation is [`do`](../documentation/control-flow/do.md), [`loop` as an expression](../documentation/control-flow/loops.md#loop-as-an-expression), [`break` and `continue`](../documentation/control-flow/loops.md#break-and-continue) and [`if` as an expression](../documentation/control-flow/conditionals.md#if-as-an-expression).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `do { … }` | An expression whose value is the value of its block, with its type and its interval. It is part of the body around it: its own scope, the facts that flow in and out, and `return`, `break`, `continue` acting on the function or the loop around. The expected type goes down to its last expression, as for a branch. Used as a statement, its value is not wanted, and its own statements warn. |
| `let x = do { let a = 1 }`, `let y = do { }` | `E-DO-1`: a value is wanted where the block gives none. |
| `loop { … }` used as a value | Its type joins the values of its `break`s as an `if` joins its branches. Each value is checked against the expected type when there is one. Otherwise a literal adapts to the others and the union must be valid ([section 5.20](#520-unions)). Its interval is the join of their intervals. |
| `break value` | Gives the value of the innermost `loop`. Without a value in a `loop` used as a value: `E-LOOP-11`. With a value in a `for` or a `while`: `E-LOOP-7`. In a `loop` used as a statement: `W-LOOP-1`, the value is computed, then dropped. |
| `for` or `while` used as a value | `E-LOOP-6` because either loop may run zero times. |
| A `loop` used as a value without any `break` | It has type `Never`. It can appear wherever a value is expected ([section 5.13](#513-never)). |
| The first statement after one that never completes by its kind | `W-DO-2`, once per block, “This code never runs”. Nothing when the statement before it has an error, and nothing in a rehearsal. Code that only the facts never reach (after `if false`, after an `assert` that always fails) gets `W-BOOL-1` on its cause instead. |

**The checked program.** `ExpressionKind::Do` holds the `Block`. `ExpressionKind::Loop` holds the body: a `loop` used as a statement is a `Statement::Expression` of type `Void`, so there is one representation of a `loop`. `Statement::Break` holds an optional value. The [lowering](lowering.md#4-statements) writes the statements of a `do` in place, then its result into its destination, and gives a loop value a local that each `break` assigns ([example](../packages/lowering/tests/programs/loop_value.ir)).

**Decided by Fable on 2026-12-20.**

- **A `do` block is an expression whose value is the value of its block.** One new kind of expression, and nothing else new.
- **`E-DO-1`** for a `do` without a value where a value is wanted.
- **The lowering writes the statements of the block in place**, then its result into the destination it was given: no temporary of its own, no new IR.
- **`W-DO-2` for code that is never reached by its kind**, once per block, and still checked then left out (rule 4).
- **Only `loop` is a value** (`E-LOOP-6` for `for` and `while`).
- **One representation of a `loop` and of a `break`.** The type of a loop value is the join of its `break` values, as for the branches of an `if`.
- **A loop value is declared before the loop without a value**, as an `if` value, and each `break` assigns it before leaving. A declaration receives it directly.
- **A rehearsal of a loop and its last walk take the same path**: the values of the `break`s are joined again at each pass.

**Decided while building it.**

- **A `loop` at the end of a block is a statement**, as the documentation says of a block that ends with a loop: `do { loop { break 1 } }` has no value. A `loop` is a value where an expression is expected: after `=`, as an operand, after `return`, as the body of a function written as an expression.
- **A `do` hands its place down as it is**: as an operand, its arithmetic is an intermediate result, exactly as written in place. A `do` used as a statement counts as an effect, like an `if`, so that only its own statements warn `W-DO-1`.
- **Every `break` checked counts in the type of the loop**, one that is never reached included, as every branch of an `if` does. A join that fails reports at the first `break` value of the join and keeps the type joined before.
- **A `loop` used as a statement keeps its nesting**: it is checked as a statement, one level for its block, as before this slice. A loop value nests one level more, as any expression.

**Other uses of `do`.** A `do` is a scope for [`provide`](#requirements). `start do` requires level 5.

### 5.12 Integer division, remainder and power

The documentation is [arithmetic](../documentation/operations/arithmetic.md#division) and [result types](../documentation/values/numbers.md#result-types). The proof is the one of [a clause at a call](#56-where).

**Accepted.**

| Expression | Result | Required fact |
| --- | --- | --- |
| `a // b` | The quotient rounded towards negative infinity | `b != 0` |
| `a %% b` | `a - (a // b) * b`, zero or of the sign of `b` | `b != 0` |
| `a ** b` | The integer power, with `0 ** 0 == 1` | `b >= 0` |

**The proof.** [`Facts::prove_condition`](../packages/checker/src/facts.rs) asks for both outcomes. If the false one is never reached, the operation can run. A literal or a range can settle it. So can `if d != 0`, the `else` of `if d == 0`, `while d > 0`, an `assert`, a `where` or a saved test. The false outcome of the equality remembers the test even when the interval still spans zero ([section 5.9](#59-a-test-that-the-facts-remember)). Each operation uses the facts at its right operand. A later operand in a chain cannot supply the proof.

**The ranges.** [Interval arithmetic](../packages/checker/src/intervals.rs) takes the two signs of the divisor separately. Negating both operands preserves the quotient and negates the remainder. For positive divisors the quotient reaches its extremes at the corners. The remainder is between zero and the divisor minus one, and at most the dividend when the dividend is non-negative. Both ends of the full remainder range occur if the dividend interval crosses a multiple of the divisor. Otherwise the quotient is fixed and the remainder is linear. Consider together all consecutive divisors that keep that quotient. The walk follows the first 64 quotients from the largest divisor, and past them the divisors left give any remainder below them: a prime near 2^53 divided by every divisor up to its square root has one quotient per divisor, 9·10^7 of them, and took 3.5 s to check (decided by Fable on 2026-12-20). For powers, take the first and last exponents of each parity and the extreme bases, including zero when present.

**The checked program.** Each result is a new value with its interval. The three additions to `ArithmeticOperator` carry the same overflow verdict as multiplication. A possible overflow leaves only the destination range ([section 6.6](#66-overflow)).

**Decided by Fable on 2026-12-20.**

- **Operators.** Accept the three rows and `//=`, `%%=`, `**=` on the integers of [section 5.1](#51-sized-and-ranged-integers). Keep the grouping of the parser, including right association for powers.
- **Proof.** Use the condition of a `where` with the right operand as its argument. No new fact is needed.
- **Impossible.** If the true outcome is never reached, give `E-NUM-12` for both a zero divisor and a negative exponent.
- **Unproved.** An unhandled failure gives `E-ERR-3` at the operand. The [ordinary error rules](#525-errors) apply to `try` and `catch`.
- **Overflow.** A bound above `UInt128.maxValue` or below `Int128.minValue` lies outside every type. A result always outside gets `E-NUM-10` or, for the JavaScript bound alone, `E-NUM-19`. Only a possible overflow needs `or stop`. It uses the ordinary integer overflow stop.
- **IR.** [`floor_divide`, `floor_remainder` and `power`](intermediate-representation.md#25-values) promise a valid right operand. The validator checks constants and the interpreter verifies the promise at run time, with status 70 on failure.
- **Engines.** Both compute exactly within the target bounds. On JavaScript use `Math.floor` on the quotient, adjust a nonzero remainder of the wrong sign by adding the divisor once, and compute powers by multiplication. Turn both forms of zero into `0`.

**Known limits.** `if d < 0 or d > 0` does not prove `d != 0`: a remembered condition is matched as written ([section 5.9](#59-a-test-that-the-facts-remember)), and this `or` is not written as the negation of an equality. Each side alone proves it through the interval. In code that is never reached the proof is still asked, as for a value that does not fit ([section 5.2](#52-facts-in-branches)): only a `where` is taken as proved there.

**Runtime checks (16, 2026-12-21).** The checker holds an uncertain right operand once. A successful comparison returns it for the operation. The other branch throws `DivisionByZero` for `//` and `%%` or `ArithmeticError` for a negative exponent. Interval analysis excludes zero divisors and considers only nonnegative exponents. An overflow in the successful operation can still stop the program.

**Integer conversions.** A conversion to a range that contains the input uses a store. Disjoint ranges give `E-NUM-10`. For an overlap, only the uncertain lower and upper bounds are tested, and the conversion keeps their intersection. The failure constructs the message with the original input. The [lowered example](../packages/lowering/tests/programs/guarded_arithmetic.ir) contains all three operations, including the direct store after a proof.

For floats and `/`, see [section 5.14](#514-floats).

### 5.13 `Never`

The documentation is [special types](../documentation/types/operations.md) ("`Never` is the type of an expression that never produces a value"), [return type and effects](../documentation/functions/defining-functions.md#return-type-and-effects) ("A function whose return type is `Never` never returns"), [`loop`](../documentation/control-flow/loops.md#loop) and [`if` as an expression](../documentation/control-flow/conditionals.md#if-as-an-expression) ("A branch that leaves … has the type `Never`").

**Accepted.**

| Construct | Rule |
| --- | --- |
| `(…): Never =>` | The result type of a function. Its body must never complete: an end that can be reached, or a `return`, is `FN012`. A body written as an expression may be a `loop` without `break`; a `break` there gets the diagnostics of a loop value (`E-LOOP-11`). |
| A function without a written result | A body written as an expression has the type of that expression: `Never` when it never completes and holds no `return`, as in `() => loop { … }` and `() => fail()`. A block returns nothing, as documented: its result is `Void` even when it never completes, and its signature says `Never` for a caller to know it. |
| A call of a function of type `Never` | It never completes, like a `loop` without `break`: the code after it is never reached, the next statement of its block warns `W-DO-2` and is left out, and the facts after it come from the other ways only. |
| A branch, a block or a body that ends with such a call | It contributes no value. An `if` gets its type and interval from the branches that complete. |
| `1 + return`, `1 + fail()`, `console.log(fail())`, `let x = fail()`, `return fail()` | The operand leaves. The enclosing operation never runs. A `return` that runs must still give the result expected by its function. |
| `value ?? return`, `ready or return`, `skip and continue` | The right side leaves only on the path that evaluates it. The path that skips it supplies the result and the facts after the operation. |
| `Never` as the type of a parameter or a value | It has no inhabitants. No expression that completes can supply it. |

With `fail` of type `Never`, `if i < 0 { fail() }` leaves `i >= 0` to the code after it, and `let value = if ready { level } else { fail() }` is an `Int8` with the interval of `level`.

**The checked program.** A checked expression that cannot complete has type `Never`. No local ever receives its value. A call of a function returning `Never` appears as a statement when evaluated, including in the terminating arm of a fallback ([lowering](lowering.md#3-expressions)).

**Decided by Fable on 2026-12-20.**

- **Level 1 introduced `Never` as a result.** Level 2 also needs it in storage positions after specialization or type subtraction.
- **A function declared `Never` must never complete.** A body that can reach its end, and a `return` in it, are `FN012`: the message names what completes and says that a function of type `Never` always stops the program or loops forever.
- **A function without a written result type is `Never` only when its body is an expression that never completes and holds no `return`.** A block without a written type is `Void` whatever it holds. The documentation asks a block to declare what it does (“A block without a return type returns nothing”), and reading `Never` from a block would check every block body when a call needs it, with a result that a cycle of calls reads too early. A function that calls itself still needs a written type.
- **A call of a `Never` function never completes**: the code after it is never reached, and a branch that ends with it adds nothing to the value of its `if`, like a branch that ends with `return`.
- **A value that never arrives is accepted where a block ends, and as a statement.** Slice 5b extends this rule to operands.
- **`function server = (): Never => loop { … }` is valid**: the body of a function written as an expression may never complete when its type is `Never`.
- **The lowering writes the call as a statement**, with nothing after it in its block ([lowering](lowering.md#3-expressions)).

**Decided while building it.**

- **An `assert` that always fails does not make a body `Never`.** It completes by its kind ([section 5.4](#54-assert)), so `(): Never => { assert false }` is `FN012`, besides the `W-BOOL-1` on its condition. Only the statements that never complete by their kind count, as for rule 4.
- **A `while true` completes for the rule of dead code** ([section 2.4](#24-decided-for-level-0)), so a body that ends with one is not `Never`: write `loop`.

**Operands (5b).** The parser already admits `return`, `break` and `continue` in expression position. [The same statement checks](../packages/checker/src/statements.rs) validate the destination and the value carried by the jump. A bare `return` fits in `1 + return` in a procedure. In a function returning an integer it needs a value, as in `1 + return 2`. A `return fail()` never performs its outer return, even in a function declared `Never`.

- **Eager operands** run from left to right. When one cannot complete, [`Value::stopped`](../packages/checker/src/values.rs) retains the evaluated prefix as a block ending with that operand. For [an interrupted call](../conformance/level-1/never/operands.fa), later arguments, omitted defaults and the call itself never run. The same applies to [composite expressions](../conformance/level-1/never/inside-expressions.fa) and [collection operations](../conformance/level-1/never/collections.fa). A declaration keeps its name in scope to check later statements, and emits no store. The first subsequent statement still warns `W-DO-2`. A field declared in a record type needs a usable type even if its default never completes. Without an explicit field type this is `E-DECL-11`.
- **Short circuits** split the facts before checking the right operand. If it leaves, the other path survives alone. An [`and` or `or`](../conformance/level-1/never/short-circuit.fa) with a terminating right operand becomes an `if` with one constant arm. A comparison chain can similarly reach a third operand only after a true first comparison. For `??`, the result comes from the present alternative. A possible `break` counts on either path.
- **Guarantees** are proved where the source gives its result. Written branches, blocks and loop exits pass that obligation to their results. An operation implemented internally as an `if` or a `do` block still owes a proof at the operation itself ([cases](../packages/checker/tests/cases/never/jump-errors.fa)).

**Stored types.** An empty [type difference](../conformance/level-2/type-difference/ranges.fa) or a specialized range can appear as an item type. `Never?` reduces to `None`. Lowering preserves the effects of reading an impossible item, including a possible bounds failure. An impossible storage slot uses the representation of `None`. A function without a returning path still has the IR result `Never`.

### 5.14 Floats

The documentation is [numbers](../documentation/values/numbers.md#floats) and [arithmetic](../documentation/operations/arithmetic.md#division). The engines share the rules of [binary64](intermediate-representation.md#binary64).

**Accepted.**

| Expression | Result |
| --- | --- |
| `0.5`, `1e6`, `-0.0`, `let x: Float64 = 2` | A `Float` constant |
| `-x`, `x + 1`, `2 - x`, `x * y`, `x / y` on floats | A `Float`, with no overflow check |
| `x // y`, `x %% y`, `x ** y`, `x // 0.0`, `2.0 ** -1` on floats | A `Float`, with no overflow check and no proof of the right operand |
| `22 / 7` | `Float(22) / Float(7)` |
| `0 < x <= 1` | A `Boolean`. The middle operand is read once |
| `Float(count)` | The nearest `Float` to the integer |

**The checked program.** `ExpressionKind::Float` holds the bits of the constant so the two zeros stay distinct. The parser has already rounded a decimal with a point or an exponent. For an integer literal, the bits from the highest to the lowest set bit must fit the 53 bits of the significand. Where a type expects a float (a declaration, a parameter, a result), this test replaces the bounds of `Integer`: even on JavaScript, 2^53 fits a `Float` exactly and 2^53 + 1 does not. Beside a float operand, the literal is checked as an integer first, then `Checker::adapted` makes it the float: in an operation it takes the kind of the other operand, and in a chain of comparisons that holds a float every integer literal is a float. The integer zero has no sign, so `-0` adapts to `0.0`.

`Value::into_float` gives the same `ToFloat` for an explicit conversion and for each integer operand of `/`. The rest uses the ordinary arithmetic, comparisons, templates, calls and assignments. A compound assignment checks the type of the result against the place that receives it.

**The facts.** [`Interval::of_type`](../packages/checker/src/intervals.rs) gives a float no interval. So `comparison_condition` gives no bound, as for strings. Both paths remain open, including the path that skips the rest of a chain. A saved Boolean can have a known truth value without stating anything about the floats. With NaN, both `a < b` and `a >= b` are false.

**Decided by Fable on 2026-12-20.**

- **One type.** Both `Float` and `Float64` name it. Messages say `Float`. `Float32` came with slice 6c2, below.
- **Literals.** A decimal with a point or exponent gives the nearest float. An integer literal adapts exactly at a written type, parameter, result, arithmetic operand or comparison operand. A literal that overflows or an inexact adaptation gets `E-NUM-8`. A float literal never adapts to an integer.
- **Two kinds.** Mixing kinds in arithmetic or a comparison gets `E-NUM-11` with the conversion to write, like `Float(count) * ratio`.
- **Operations.** Accept the operations above and their compound assignments. Division never throws, even at zero. Integer `/=` gets `E-TYPE-1` because the quotient is a float.
- **Comparisons.** All six follow IEEE 754. A chain is the `and` of its links. No branch, loop, `assert` or saved test learns a float bound or decides a float comparison. Comparing floats in a clause or predicate gets `E-CONTRACT-2`.
- **Conversion.** `Float` rounds an integer and leaves a float unchanged. The integer types provide explicit rounding methods.
- **Printing.** Both console calls and templates give the [text of the IR](intermediate-representation.md#25-values), including `0` for both zeros. A string plus a float gets `E-STR-7`.
- **Other uses.** Ranges and `for` still take integers. A float has no range. Its methods and the constants of the float types came with slice 6c3: see [section 5.26](#526-built-in-members).

**Decided by Fable on 2026-12-20, for floor division, remainder and power.**

- **Two floats** (an integer literal beside a float adapts, as for `*`) give a `Float` for `//`, `%%` and `**` and for `//=`, `%%=`, `**=`, by the path of the float `+` and `*`: no overflow, no interval, no proof of the right operand. `prove_operand` is the rule of the integers, so `7.5 // 0.0` and `2.0 ** -1.0` are accepted. The one refusal that existed for these operators on floats is removed; no path is added.
- **An integer beside a float** keeps `E-NUM-11` with the conversion to write, and `count //= 2.5` on an integer too. Two integers keep every rule of [section 5.12](#512-integer-division-remainder-and-power).
- **The values** are those of the [IR](intermediate-representation.md#25-values): the quotient and the remainder by the rule of the integers, the power of the platform.

**Decided while building it.** The alias `Float64` names the same conversion. A conversion checks its argument as an operand, so an integer it converts must fit the target's `Integer`. A literal adapts after its operands are checked, never by reading ahead: the first version checked the operand after a leading literal before the literal, and had to save and restore the facts of a chain around it.

**Known limits.** Beside a float operand, an integer literal beyond the range of `Integer` on the target (2^53 on JavaScript) is refused as an integer (`E-NUM-19`, `E-NUM-7`) where the documentation lets it adapt: `ratio * 9007199254740992` is written `ratio * 9007199254740992.0`.

**`Float32` (slice 6c2).** Decided by Fable on 2026-12-20.

| Expression | Result |
| --- | --- |
| `let small: Float32 = 0.1`, `let large: Float32 = 16_777_216` | A `Float32` constant: the nearest binary32 value of a float literal, an integer literal held exactly |
| `single + 1.5`, `single * 2`, `single < 0.5`, `single == 0.1`, `-single`, `single // 0.5`, `total += 0.1` | A `Float32`, the literal adapted beside it |
| `let double: Float = single`, a `Float32` argument, result or field where a `Float` is expected, `if c { single } else { pi }` | A `Float`: every binary32 value is one |
| `Float32(count)`, `Float32(pi)`, `Float32(single)` | The nearest `Float32` |
| `Float(single)`, `Float64(single)` | The same value as a `Float` |
| `let huge: Float32 = 1e39` | `E-NUM-8`: "This literal is too large for a `Float32`" |
| `let inexact: Float32 = 16_777_217` | `E-NUM-8`: "A `Float32` cannot represent 16777217 exactly" |
| `single + pi`, `single == pi`, `single * count` | `E-NUM-11`: "Cannot add a `Float32` and a `Float`: write `Float(single) + pi`", and `single * Float32(count)` |
| `let narrow: Float32 = pi` | `E-TYPE-1` |

- **A type beside `Float`.** `Type::Float32` is a number, and every question that asked for a float asks `Type::is_float`: a negation, two operands of one float type, a conversion, a float pattern in `when`. Two operands of different float types fall to the path of an integer beside a float, `E-NUM-11`, whose conversion goes to the wider float of the two.
- **A store widens, a comparison does not.** `Types::accepts_with` leaves two different number types to its caller: a store accepts an integer inside the range and a `Float32` as a `Float`, a comparison accepts any two integers and never two float types. A written union `Float32 | Float` is a `Float`.
- **Literals.** A float literal takes the float the place wants, and beside a `Float32` operand it becomes a `Float32`, through `Checker::adapted` as an integer literal does. `Type::nearest` rounds it, ties to even. An integer literal adapts when the float holds it exactly. Both refusals are `E-NUM-8`.

**Slice 6c3.** The constants (`Float.maxValue`, `Float32.epsilon`) and the methods of a float (`isNaN()`, `round()`, `sqrt()`) are [built-in members](#526-built-in-members).

#### Percentages

A [percentage](../documentation/values/numbers.md#percentages) is a number with its own type. The parser limits the suffix to literals and parenthesized expressions. The checker gives `50%`, `(width + margin)%` and `Percentage(value)` the same `ToPercentage` operation on an integer or a float. A plain literal where a percentage is expected gives `E-NUM-9`. An explicit conversion such as `Float(50%)` reads the fraction.

The [arithmetic rules](../packages/checker/tests/cases/percentages/arithmetic-keeps-the-result-type.fa) keep the percentage type for addition, subtraction and multiplication between percentages, negation and `abs()`. Division between percentages gives a `Float`. Multiplication by a float in either order gives that float type. Other arithmetic mixes and comparisons across types give `E-NUM-11`. Comparison within the type follows the rules for floats, including NaN. A percentage literal pattern in `when` or `is` compares the fraction, so `25%` covers `25.0%`.

### 5.15 Optionals

The documentation is [optionals](../documentation/values/optionals.md) down to "Testing for none", [equality and `is`](../documentation/operations/logical.md#equality) and [inferred types](../documentation/values/declaring-values.md#inferred-types). The IR is the one of [optionals](intermediate-representation.md#optionals).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `T?`, `Optional<T>`, `T \| None`, `None \| T` | The union of `None` and `T` ([section 5.20](#520-unions)). `T??` and `Optional<T?>` are `T?`, `None?` is `None`. |
| `none` | A literal of type `None`. |
| A `T` or `none` where a `T?` is expected | A declaration with a type, an assignment, an argument, a `return`, a result, a branch, a `break`: the value is checked against `T` as if `T` were expected, so `let ratio: Float? = 1` holds `1.0`, `let small: Int8? = 200` is `E-NUM-6` and a proved integer fits a ranged optional. |
| A `U?` where a `T?` is expected | When every `U` is a `T` by types alone: `(Integer where self is in 0..=9)?` goes into `Integer?`, not the reverse. |
| Two ways of an `if`, a `do` or a `loop` value | When one gives `none` or an optional, the optional of what the other values give together: `if found { 5 } else { none }` is an `Integer?`, two `none` give `None`. With an expected type, that type. |
| `==`, `!=` | An optional beside its inner type or beside another optional whose inner type compares, `none` beside an optional or `None`. An integer literal adapts beside an optional float. |
| `value is none`, `value is not none` | `value == none` and `value != none`, the same node, built by the test of the `none` pattern ([section 5.17](#517-when)). |
| `console.log`, `console.error`, a template | Print the value of an optional, or `none`. |

**Refused.**

| Construct | Code |
| --- | --- |
| A value that may be `none` where `none` is not accepted | `E-OPT-1`, and `E-OPT-2` for the literal `none` |
| An operand that may be `none` of arithmetic, an ordering, `not`, a prefix `-`, `+` on strings, a compound assignment | `E-OPT-1` |
| An optional as a condition (`if`, `while`, `assert`, `and`, `or`) | `E-BOOL-1`, which names the type |
| `5 == none`, `"text" != none` | `E-CMP-1`, as `"text" == 5` |
| An optional integer beside a float | `E-NUM-11` |
| `is none` on a value that is never `none`, `is not none` on a `None` | `E-CMP-7`. The other way round, the test is always true: `W-CMP-1`, and its value is `true` once the value is evaluated ([section 5.17](#517-when)) |
| `let best = none` | `E-DECL-11` |
| `Void?`, `Never?` | `E-OPT-9` |

**The checked program.** `Checker::optional` builds the union of `None` and `T`. `ExpressionKind::None` is the literal. The [lowering](lowering.md#3-expressions) writes a plain store for either alternative.

**Where an optional takes the path of any other value.** `Checker::typed` checks the value through `goes_into`, then `fits` for an integer. `Checker::wanted` selects the expected alternative by kind for literals and arithmetic. A join forms the union of the ways ([section 5.20](#520-unions)).

**Decided by Fable on 2026-12-20.**

- **The types.** `Type` stays `Copy`. `Void?` and `Never?` are `E-OPT-9`.
- **`none` is a literal of type `None`.** A declaration without a written type whose value has the type `None` is `E-DECL-11`.
- **What goes where.** A value that may be `none` where `none` is refused is `E-OPT-1`, the literal `none` there is `E-OPT-2`, and any other mismatch keeps `E-TYPE-1` with the optional named in the message.
- **Operations** refuse an optional operand with `E-OPT-1`, conditions with `E-BOOL-1`.
- **The type of two ways** is the optional of what the other values give together, and two `none` give `None`.
- **Equality** takes two operands when one goes where the other is expected. A value that is never `none` compared with `none` is `E-CMP-1`. An optional never joins a chain of order comparisons.
- **`is none` and `is not none`** are `== none` and `!= none`. A test that is never true is `E-CMP-7`, one that is always true `W-CMP-1`.
- **Printing** writes the value or `none`.

**Decided while building it.**

- **A test that is always true is `do { value; true }`.** The value is still evaluated, for its effects, and the test is the constant. The checked program gives it no interval, so an `if` on it reports `W-CMP-1` alone and not `W-BOOL-1` too: one problem, one diagnostic. Since [section 5.17](#517-when) a value that is not a local is held in an unnamed local first, and the test is the constant `true` after it.
- **An operand of type `None` counts as one that may be `none`**: `"a" + none` and `let count: Integer = absent`, with `absent: None`, are `E-OPT-1`; only the literal is `E-OPT-2`.
- **`not` refuses an optional with `E-OPT-1`** and `and`, `or` with `E-BOOL-1`, as the decision says, though both read a Boolean: `not` is an operation, `and` and `or` are conditions.
- **A join with an expected optional type takes that type.** Each way has already gone where it is expected, and an `Integer` literal joined with `none` would otherwise give an `Integer?` that a `UInt8?` refuses by types alone.

See [section 5.21](#521-safe-access) for safe field access.

### 5.16 Narrowing and `??`

The documentation is [optionals](../documentation/values/optionals.md), [narrowing](../documentation/control-flow/conditionals.md#narrowing), [fallback](../documentation/operations/logical.md#fallback-for-optionals) and [inferred types](../documentation/values/declaring-values.md#inferred-types). The [facts](#6-facts-and-contracts) know the position of the alternative in the union of `None` and `T` ([section 5.20](#520-unions)).

**Accepted.**

| Construct | Rule |
| --- | --- |
| An optional local or parameter | Its position is 0 for `none`, 1 for a value of type `T`. Joins and loop rehearsals use the same bounds as for a Boolean. |
| A parameter or call result without a contract, a written optional type | Either position. In `let sum: Integer? = 0`, `sum + 1` is `E-OPT-1` and `sum ?? 10` is valid. |
| A declaration without a written type | `let alias = found` shares the position, so a test of `found` narrows `alias`. |
| An assignment | The position of the assigned value. After `sum = 0`, `sum` holds a value. After `sum = find()`, either position is possible. |
| `value is none`, `value == none`, `none == value` | The condition “the position is 0”. `is not none` and `!=` negate it. A saved test, early exit, `assert` or `while` uses that same condition. |
| `while let item = source { … }` | Recheck the optional source at the start of each round. The body sees its present outcome and binds an immutable copy without `None`. The absent outcome joins the exits from `break`. |
| `maybe == 42` | True selects the integer alternative and fixes its payload at 42. False leaves both positions possible. |
| A read at a known position | At 1, the inner type with any known bounds or literal facts. At 0, a value of type `None`. |
| `left ?? right` | The left side when it is not `none`, else the right side, which runs only then: it is checked with the left side absent, and the facts after join the way that skips it, as for `or`. The type is the type of two ways, the inner type of the left side and the type of the right side: optional only when the right side is, a literal adapts (to a float too), and an expected type goes to the right side and its optional to the left side. A chain is read from the left. |
| `??` on a value that is not an optional by its type, narrowing included | `E-OPT-6`: `5 ?? 0`, `none ?? 0`, a narrowed read, the second `??` of `a ?? 1 ?? 2`. |
| `?? return` | The absent path returns from the enclosing function. Only the present path contributes a value ([section 5.13](#513-never)). |

**The checked program.** A narrowed read keeps its node, `ExpressionKind::Local`, with the narrowed type: a read whose type is not the type of its local. `ExpressionKind::Fallback` holds the two sides of one `??`; a chain nests from the left. The [lowering](lowering.md#3-expressions) copies a narrowed read into a local of its type, the store where the interpreter verifies the proof, and writes `??` as an `if` on `equal(left, none)`.

**Decided by Fable on 2026-12-20.**

- **A read narrows by position.** Equality between two optionals gives no condition. A literal comparison can also restrict the payload.
- **`??`** gives the left side unless it is `none`, evaluates the right side only then, and refuses a left side that is not an optional with `E-OPT-6`. It is a node of its own.
- **The lowering** copies a narrowed read into a local of its type and writes `??` as an `if`.
- **`maybe == 42`** proves both presence and the value on the true path.

**Decided while building it.**

- **A join of two different alternatives** leaves the position unknown.
- **A narrowed read of `None` declared without a type is `E-DECL-11`**, as any value of type `None`.
- **An `E-OPT-6` names the left side** and says that it is never `none` here, or always.

**Positions in contracts (8d). Decided by Fable on 2026-12-20.**

- **A clause or predicate tests the position as an `if` does.** A `where` narrows the body, a predicate narrows both branches even through a saved test, and after `let found = find()` the guarantee `ensures result is not none` lets the caller read `found` as the inner type.
- **A guarantee about a parameter holds for the value passed.** Even a function without a result can prove `ensures value is not none`, for example with an `assert`. The caller learns it for every place still holding that value. Replacing one place leaves the others narrowed.
- **Only the position is known.** Reading the contents in a clause or predicate gets `E-CONTRACT-2`, even in the second part of `value is not none and value > 0` or through a predicate taking an integer.
- **An argument contributes its position in the parameter type.** A plain value, even `0` or `false`, proves `where value is not none`. Passing `none` refutes it (`E-CONTRACT-1`). The rule holds inside a clause and a predicate too.

**Call results.** A read of a place can narrow. Even with `ensures result is not none`, `filled(x) + 1` gets `E-OPT-1`. The checker accepts `let n = filled(x)` followed by `n + 1`. A call can pass its result directly to an optional parameter that requires position 1.

An integer or enumeration alternative also carries its payload bounds. A literal or range pattern can narrow both the position and the payload. [String tests](#520-unions) remember exact contents. An operand first read after a short circuit contributes its full range on the skipped path, so the resulting Boolean only narrows it on the appropriate outcome. Assigning a new value changes the source identity and ends that proof.

### 5.17 `when`

The documentation is [`when`](../documentation/control-flow/conditionals.md#when), [`if` as an expression](../documentation/control-flow/conditionals.md#if-as-an-expression), [matching a range](../documentation/values/ranges.md#matching-a-range) and [optional narrowing](../documentation/values/optionals.md#narrowing).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `when value is { … }` | A statement or a value. The subject runs once. The first matching branch runs. Its body can be a single expression or a block. |
| `-1`, `true`, `-0.5`, `"yes"` | Equality with the subject. An integer literal beside a float adapts as in a comparison. |
| `low..high`, `low..=high`, `low..`, `..high`, `..=high`, `..` | An integer subject and integer expressions as bounds. The lower bound is included. Only `..=` includes the upper bound. An omitted bound gives no test. |
| `"y" \| "yes"` | Alternatives in source order. The first match skips the rest. |
| `none` | Matches the single value of `None`, including in an alternative such as `none \| 0`. |
| A subject of type `T?` | A literal other than `none` or a range tests the value of type `T` only if present. A local narrows as in an `if`. |
| `pattern as name` | An immutable branch-local name for the matched value. A single qualified [union member](#523-named-unions) can expose its data. A list of alternatives binds the whole matched value. |
| `else` | Last. Required for a string or a float unless a type pattern covers it. For integers and Booleans the patterns alone can cover all possible values. |

**Refused.**

| Construct | Code |
| --- | --- |
| A missing case, even in a statement | `E-WHEN-1` names the first gap, like `5` or `101..`, or names the missing type |
| `300` on an `Int8`, a string on an integer, an empty or disjoint literal range, a range on a float | `E-WHEN-3` |
| A noninteger bound | The diagnostic of the ordering, like `E-CMP-1` for a string or `E-NUM-11` for a float |
| A tuple pattern, an `else` before another branch | `E-WHEN-5`, `E-WHEN-8` |
| A guard, `else as`, a missing subject | The parser reports `E-WHEN-4`, `E-WHEN-6`, `E-WHEN-7` |
| `none` on a subject whose type on entry excludes it, or a value pattern on `None` | `E-WHEN-3` |
| Destructuring after `as` | The branch binds a [pattern](#75-binding-patterns) on the narrowed value or its payload. |
| A `when` in a clause or predicate | `E-CONTRACT-2` |

**The checked program.** [A statement on a local](../packages/lowering/tests/programs/when_statement.ir) is an `If` chain. [A value on a call](../packages/lowering/tests/programs/when_value.ir) is a `Do` block with a declaration and the chain as its result. A branch without braces goes through the same block checker as a block of one item. Nothing changes in the lowering, the IR or the engines.

**Decided by Fable on 2026-12-20.**

- **A `when` is an `if` chain.** `compared` builds `subject == literal` and the comparisons of `low <= subject and subject < high`. `logic_chain` joins the bounds with `and` and the alternatives with `or`. Each takes the same path through the facts as a written test. `if_chain` takes its tests from the caller and checks the blocks, their effects and their values with the same `Wants` and `join`.
- **The subject runs once.** A local is read under its own name, so a branch learns about that local. Any other subject initializes an unnamed immutable local before the chain.
- **The patterns of this slice** are the four kinds of literal, ranges, alternatives and a final `else`. Slice 12b adds `none`.
- **A pattern must be possible by type.** A literal or range outside the type is an error. Facts that exclude it at this point do not make it an error.
- **Every value must be handled.** Literals and ranges with literal bounds count. The interval known on entry counts too. After `if count < 0 { return }`, `0` and `1..` suffice. Without a written `else`, the last branch becomes the `else`, with the facts of its test and no conditional jump.
- **Both warnings use the whole type.** A branch that adds no values gets `W-WHEN-1`. Repeated strings and floats count by equality, so `0.0` covers `-0.0`. An `else` after the whole type is covered gets `W-WHEN-2`, including for ranged integers. The generated comparisons never warn `W-BOOL-1`.
- **One set of integers suffices.** [`IntegerSet`](../packages/checker/src/integer_set.rs) starts with the range of the type, `0..=1` for a Boolean. Removing an interval says whether anything changed. Emptiness decides the warning on `else`. The first remaining run inside the interval known on entry gives the exhaustiveness error.

**Optional subjects (12b). Decided by Fable on 2026-12-20.**

- **`none` is `subject is none`.** Both compare with `none`. In [the matching branch](../packages/lowering/tests/programs/when_optional_local.ir) a local has type `None`. After the test fails, later branches and the `else` read the inner type.
- **A value pattern requires a present value.** [Section 5.20](#520-unions) uses equality for literals and a kind test before range bounds. Alternatives keep their `or`, so `none | 0` leaves both possibilities in the branch. Generated tests give no constant-test diagnostics.
- **Coverage adds one value.** The set for `None` starts with `none` and the first match empties it. The other sets cover their types in full because the optional's interval describes presence. A `Boolean?` needs `none`, `true` and `false`. An `Integer?` can use `none`, `..0` and `0..`. A missing `none` gives “`none` is not handled” (`E-WHEN-1`). A second `none` warns `W-WHEN-1`, and an `else` after all values including `none` warns `W-WHEN-2`.
- **[A call](../packages/lowering/tests/programs/when_optional_call.ir) or any other nonlocal subject** initializes the same unnamed local once, with its optional type. The facts narrow it like a named local.
- **The type on entry decides which patterns are possible.** A proved present subject needs only its inner values and refuses `none` with `E-WHEN-3`. Type patterns arrived in [section 5.20](#520-unions). Enumeration members follow in [section 5.22](#522-enumerations). Named union members and their bindings follow in [section 5.23](#523-named-unions).

**Decided while building it.**

- **A chain with only its final branch** gives that block as a `Do`. A block that gives only integer literals keeps their ability to adapt in a join, including through the declaration of a subject.
- **A computed bound can have effects.** In `..limit() | 0..` after a negative case, the last branch is certain but the call still runs. A final test with computed bounds runs as a statement in that block, preserving short circuiting and possible stops. A final test of literals alone disappears.
- **A subject of type `Void`** gets `E-DECL-9` because there is no value to hold. A loop rehearsal checks the same patterns and coverage as the final pass.
- **A subject of type `None`**, including an optional proved absent, is covered by `none` alone. When several cases are missing, the message names `none` first.
- **A covered value pattern still checks against the inner type.** After `..` leaves only `none`, the right side of the next presence test is unreachable. Its generated comparisons still check their operands against the inner type.

**`is` with every pattern of `when` (12c).** The documentation is [pattern matching with `is`](../documentation/operations/logical.md#pattern-matching-with-is), [`is` versus `==`](../documentation/operations/logical.md#is-versus-), [the tests that narrow](../documentation/control-flow/conditionals.md#tests-that-narrow) and [matching a range](../documentation/values/ranges.md#matching-a-range).

| Construct | Rule |
| --- | --- |
| `value is pattern`, or `value is in pattern` when an alternative is a range | The patterns of `when`: a literal, `none`, a range, alternatives of these. The test that a branch of `when` on `value` builds, a `Boolean` with its condition: a condition of `if`, `while`, `assert`, an operand of `and`, `or`, `not`, a value saved in a `let`. |
| `value is not pattern`, `value is not in pattern` | `not (value is pattern)`; `not (a == b)` is written `a != b`, so `is not none` stays `!= none`. |
| A local subject | Read under its own name: the facts of the test are about that local, so `score is in 0..60` narrows `score`, `maybe is in 0..5` proves `maybe` present, on both branches and after an early exit. |
| Any other subject | Held in an unnamed local first, as for `when`: `find() is none \| 0` calls `find` once. |
| A clause or a predicate | The same tests on a name, where `name` is a parameter or `result` and each alternative is an integer or Boolean literal or a range whose bounds the condition language takes: the comparisons it stands for. |

| Refused | Code |
| --- | --- |
| A test that the type of the subject decides as never true: every alternative excluded (`3 is none`, `name is in 0..5` on a `String`, a range on a float), or the type covered under `is not` (`flag is not true \| false`) | `E-CMP-7` |
| The same decided as always true (`3 is not none`, `flag is true \| false`, `absent is none`, `byte is in 0..` on a `UInt8`) | `W-CMP-1`, and the value is `true` after the subject |
| One alternative excluded among others (`count is "yes" \| 1`) | `E-CMP-7` on that alternative |
| A test that the facts decide | `W-BOOL-1` where it is a condition, once for the whole test |
| A tuple pattern | `E-WHEN-5` |
| A subject without a value | `E-DECL-9` |
| In a clause: a string or float literal, `none` in an alternative, a subject that is not a name, an optional subject with a value pattern | `E-CONTRACT-2` |
| A pattern with a range after `is`, a stored range as a pattern | `E-CMP-5` |

**The checked program.** Nothing new: `score is in 0..60` is `0 <= score and score < 60`, and JavaScript writes `0 <= score && score < 60`. A subject that is not a local is a `Do` block that declares it and gives the test, as for `when`.

**Decided by Fable on 2026-12-20.**

- **`value is pattern` is the test that a `when` on `value` builds for that pattern**, and `is not` its negation. `pattern_test` in [`when.rs`](../packages/checker/src/when.rs) builds it, and a branch of `when` and `is` both call it: the code of `is none` that stood apart is gone, with the same checked program for a local subject.
- **The subject is evaluated once.** `Checker::held` reads a local under its own name and holds any other value in an unnamed local, for `when` and for `is`.
- **A pattern that the type of the subject excludes**: `pattern_test` leaves the excluded alternatives to its caller. `when` reports `E-WHEN-3`; `is` keeps the two diagnostics of `is none`, `E-CMP-7` for never true and `W-CMP-1` for always true, each once.
- **A test that the facts decide** warns as the condition written by hand warns, once, for the whole test.
- **The value of `is` is a `Boolean`** like any other.
- **In a clause or a predicate**, a literal or a range of literals is accepted: the condition language admits the comparisons it stands for with no new mechanism. A subject other than a name would need an unnamed local, a new mechanism, and keeps its refusal.
- **Not in this task**: type and member patterns, a binding with `as`, membership in a value.
- **The operator says whether the pattern has a range** (owner, 2026-12-31). `has_range` in the [syntax tree](../packages/parser/src/typed_syntax_tree.rs) looks at the alternatives of a pattern, and the checker and the formatter both ask it. `is_expression` reports a missing `in`, then `pattern_expression` checks the test as if the word was there, so the code below keeps its facts. `membership` gives a pattern with a range to the same function, and any other operand is a value.

**Decided while building it.**

- **A pattern that covers the whole type decides the test too**, by the same coverage that warns `W-WHEN-2` in a `when`: `flag is true | false` and `byte is in 0..` on a `UInt8` are always true (`W-CMP-1`), as `n is Integer` is in the documentation. The decision by the type wins over the facts: `score is in 0..60` warns `W-CMP-1` on an `Integer where self is in 0..=9`, `W-BOOL-1` on an `Integer` that the facts know between 0 and 9.
- **An alternative excluded among others is an error under `is not` too**: it is code that never matches, as `E-WHEN-3` is in a `when`. Only a pattern excluded as a whole decides the test.
- **`not` writes `not (a == b)` as `a != b`** and the reverse, for written code too. An ordering keeps its `not`: with a float NaN, `a < b` and `a >= b` are both false.
- **A decided test on a local is the constant `true`** with no interval: reading a local has no effect, so `do { local; true }` was not needed.
- **`E-WHEN-5` says "A pattern is never a tuple"**, for both constructs.
- **The diagnostics of a branch of `when` run after its test**, in `branch_outcomes`, off the path of the recursion through a bound such as `(when … ).. =>`: this keeps each recursive frame small. `pattern_test` leaves in `Patterns` whether the pattern added values, so that it returns a plain value.

**[Binding a pattern](../documentation/control-flow/conditionals.md#binding-the-value-of-a-branch-with-as).** Each pattern records the alternatives it matches while it computes its test and coverage. A branch receives its own scope, so a binding can shadow an outer name. The binder reads the held subject with the facts of the successful branch. A string literal contributes its exact type, so `"y" | "yes" as reply` can satisfy a parameter of type `"y" | "yes"`. Integer literals and ranges contribute their bounds even when the subject’s own facts track an optional or a union position. A qualified member on its own follows [section 5.23](#523-named-unions). In `A.First | A.Second as item`, the name instead keeps the matching member and its tag.

A range bound may contain a block that writes a mutable subject. In that case the checker saves the original value once before the first test, for both `when` and `is`. Later tests and the branch binding read that value even after a write.

**Limits.** A redundant alternative of `is` has no branch to warn about. `W-WHEN-1` applies to a whole branch. A subject evaluated into a temporary has no source local to narrow after the test.

### 5.18 Types and objects

The documentation is [objects](../documentation/values/objects.md) (the top, "Anonymous objects", "Spreading a value", "Updating several fields", "Accessing object fields", "Declaring an object type", "Creating an object", "Readonly fields", "Comparing objects"), [equality](../documentation/operations/logical.md#equality), [template strings](../documentation/values/strings.md#template-strings) (how a composite value prints), [declaring types](../documentation/types/declaring-types.md) ("Declaring types", "Anonymous types", "Type aliases", "Creating values of a type") and [structural typing](../documentation/advanced/structural-typing.md) ("Types are constraints", "Supersets", "What is compared", "Copying narrows, referencing does not", "Object literals have exactly the expected fields", "Mutating through a narrower type"). The IR uses [structural records](intermediate-representation.md#structural-records).

**Accepted.**

| Construct | Rule |
| --- | --- |
| `type Name = T` at the top level | `Name` is `T`: `type UserId = Integer` makes one type of the two. A type is found whatever the order of the declarations, by a value, a function or another type. |
| `{ x: Integer, y: Integer }` | An object type, written anywhere a type is written: its fields in the written order, each once (`E-DECL-2`), each with a type that has values. |
| `let human: Human = superHuman`, `logName(superHuman)` | An existing value may have more fields and give them in any order. Each field of the expected type must be present and accept the supplied field by type alone, even inside another object, an optional or a tuple. |
| `if flag { hero } else { human }` | With no expected type, the object type that accepts the other. When both do, the first determines the field order, defaults and writability. |
| `Point { x = 0, y = 0 }`, or `{ x = 0, y = 0 }` where a `Point` or a `Point?` is expected | A declaration with a type, an assignment, an argument, a result, a `return`, a branch, a field. Exactly the fields of the type, each once, in any order: an unknown field is `E-OBJ-1`, a field given twice `E-OBJ-3`, a missing field `E-OBJ-2` unless it has a default or accepts `none`. Each value goes into its field as an argument into its parameter: a literal adapts, a proved integer fits a range, a `T` and `none` go into a `T?`. A field may write its type too (`x: Int8 = 1`): the value goes into that type, then into the field. |
| `{ count = 1 }` without a type | The fields in the written order, each with the type that a declaration without a type gives its value (`{ count: Integer }`), or the type it writes (`{ count: Int8 = 1 }`). `none` without a type is `E-DECL-11`, a value without type `E-DECL-9`, a field without a value `E-DECL-10`. |
| `type Settings = { port = 80, host: String? = "localhost" }` | The default supplies the widened type of `port` and must fit the written type of `host`. An explicit `none` replaces the default. |
| The values of a literal | Written values in source order, then missing values in field order. An omitted field takes its default if it has one, otherwise `none` if its type allows it. |
| `readonly balance: Integer = 0` | A literal may give `balance` and a read may use it. Assigning to or through it on a mutable object gives `E-OBJ-10`, including compound assignment. |
| `let origin: Point = Point { … }` | `W-OBJ-1`, at the type written again, and the same for a field that writes its type. |
| `object.field`, `line.start.x` | Each step must be present (`E-OPT-1`) and name a field of the current type (`E-OBJ-5`). Tests on paths rooted in a local or parameter can narrow a later read. |
| `object.field = value`, `line.start.x += 1` | The root must be mutable (`E-DECL-4`). Check the value against the declared type of the destination. A replacement changes the facts about the field and the paths below it. |
| An object | A value: a local, a parameter, a result, the value of an `if`, a `do`, a `loop`, an optional. `mutable copy = original` then a change of `copy` leaves `original` as it was: a store of the IR copies. |
| `Point(3, 4)` | `E-OBJ-6`, which shows the braces to write. |
| `{ name, age = 31 }` | A field written alone is `name = name`: the value is a read of the name, narrowing included, so an unknown name is `E-DECL-1`, a value of another type `E-TYPE-1` and a name given twice `E-OBJ-3`. It mixes with the other fields, with or without a type. |
| `line == other`, `maybe != origin`, `maybe == none` | One type must accept the other. Equality compares the accepting type's fields deeply. It can establish the presence of an optional and gives no facts about fields. |
| `console.log(point)`, `"{point}"` | An object is printed as any value, as the IR prints a record: `{ x = 1, y = 2 }`, fields in the order of the type, strings quoted, `none` for an absent field or object. |
| `{ ...defaults, port = 8080 }` | The spread gives every field of its source by name, a copy as any store makes. The source is any expression of an object type, evaluated once at its place in the written order; an optional is `E-OPT-1` until the facts prove it present, any other value, a tuple included, `E-TYPE-1`. A field written after it, or a later spread, replaces what it gives; a field written before a spread that gives it again is `E-OBJ-8`. With an expected type, each field it gives must be a field of that type (`E-OBJ-1`) and goes there as any value does (`E-TYPE-1`); the others take their default, `none`, or `E-OBJ-2`. Without one, the literal has the fields in the order each first appears, and a value or a spread that replaces a field goes where its type is expected and keeps it. |
| `settings .= { port = 8080, secure = true }` | On the place that `settings.port = …` accepts: a `mutable` local or a path below one, of an object type that is not a tuple (`E-TYPE-1`), never through a `readonly` field (`E-OBJ-10`), present by the facts (`E-OPT-1`); a `let` or a parameter is `E-DECL-4`. The right side is a literal written in place, the shorthand included: each field of the target (`E-OBJ-1`), once (`E-OBJ-3`), not `readonly` (`E-OBJ-10`), with a value that goes into it; another right side is `E-OBJ-13` from the parser, a spread `E-OBJ-13`. Every value is evaluated first, then the fields are assigned in the written order, so `point .= { x = point.y, y = point.x }` swaps. `{}` does nothing. An update is a statement. |

**Extensions.** [Level 2](#7-level-2) adds generic, nested and block-local types, methods, private fields and type spreads. Using a type as a value gives `TY008`. [Level 3](#recursive-types) adds recursive declarations. A clause can read [stable public fields](contracts.md).

**Refused.** A missing or incompatible field in an existing value gives `E-TYPE-1`. A literal with an extra field gives `E-OBJ-1`, and `readonly` in a value literal gives `E-OBJ-10`. Equality requires one type to accept the other. An incompatible comparison gives `E-CMP-1`. Ordering objects gives `E-CMP-2`. A join can keep distinguishable [object alternatives](#520-unions).

**The checked program.** `Type::Object(ObjectId)` names the fields of the type, in `Types`. Each field keeps its name, type, `readonly` flag and the syntax index of any default. The checker alone uses that index. `Types::accepts` checks a type against another recursively. `goes_into` asks it for a value. Comparisons and joins check acceptance in both directions. A declared name leaves no trace: it is resolved to its type. `ExpressionKind::Object` holds its parts in the written order: each value with the position of its field in the type, each spread with its source and each field’s path in the source and position in the type, followed by defaults and implicit `none` values as ordinary values. `ExpressionKind::Field` reads a field of an expression by its position. `Statement::Assign` names a local and a path of record types and field positions, empty for the local itself. The [lowering](lowering.md#3-expressions) writes `record(…)` in the order of the type and reads or assigns a field as a place of its local.

**Where an object takes the path of any other value.** A literal checks each value through `Checker::value` and `Checker::typed`, as an argument; a field written without a type goes through `Checker::named`, the rule of a declaration. A field read goes through `Checker::present`, the refusal of an operand that may be `none`, so narrowing is the one of a local read. An assignment of a field checks its target as a read, then its value as an assignment of a local of that type, and a compound assignment reads the field it computes from as any compound assignment reads its local. Joins, `none`, optionals of objects and the facts of their presence need no line of their own: `Interval::of_type` gives an object no interval. A declared name and a written type go through `Checker::written_type`. A comparison of objects goes through `Checker::compared` and its rule `comparable`, printing through the checks of any printed value, and the shorthand is a `Member::Field` whose value is its own name, checked by `given_field` as any value. None of the three has a line of its own in the checker nor in the lowering.

**Configuration defaults.** The [schema](../packages/checker/src/configuration.rs) supplies built-in defaults to typed configuration objects. Each omitted setting with such a default becomes an `ObjectPart::ConfigurationDefault`, including fields of nested default objects. Helpers can read the initialized value. The marker tells [lowering](lowering.md#3-expressions) to preserve the omission for the workspace merge. Spreads and object rest bindings in configuration files and their helpers copy the source fields with their markers.

**Checking defaults.** At the field, `Checker::field_initializer` checks the expression in an empty body with the same rule as a field of an anonymous literal. An untyped field goes through `Checker::named`. At an omission, `Body::expanding_default` hides the enclosing scopes while keeping the body's locals and facts. Each use gets its own locals, loop passes and effects. The same rehearsal mechanism that silences a loop silences the repeated diagnostics. The use still records calls in its function and counts towards the depth limit. A surrounding loop rehearsal stays silent throughout.

**Reading a path.** [The path tests](../conformance/level-1/field-facts/paths-and-bounds.fa) cover a parameter, a loop variable and a tuple. `Checker::observed_field` gives each observed path a place in the facts. The key consists of the root local, the field names or tuple positions, and the declared type. The names survive different offsets in the alternatives of an object union. The checker allocates the slot on the first observation. It emits no declaration for the slot. The [lowering](lowering.md#3-expressions) still selects the original place.

**Proofs across reads.** `Checker::read_facts` applies the rules for a local to its fields. A [literal discriminant](#520-unions) also narrows the owner. Numeric payloads and string tests follow the value into the temporary of a match. A path first read in the second operand of `and` or `or` has the full range of its type on a path that skipped that read. A join keeps the facts that hold on both paths.

**Decided by Fable on 2026-12-20.**

- **`type Name = T` names `T`.** Types, functions and values share a scope. A duplicate gives `E-DECL-2`. A declaration can hide a prelude name with `W-DECL-1`. [Section 8](#recursive-types) covers a type that holds itself.
- **An object type is its fields in the written order.** `Type` stays `Copy`: its fields live in the store, which holds each list once, so `Human` and `Animal` are one type. Messages name it by its fields.
- **Literals** give exactly the fields of their type (`E-OBJ-1`, `E-OBJ-2`, `E-OBJ-3`). Each value goes into its field as an argument into its parameter. Without a type, a literal has the types of its values. The values run in the written order. The type written twice is `W-OBJ-1`, a call of the type `E-OBJ-6`.
- **A field is read with `.`**, at any depth, through an optional only once a test proves it present. A method keeps its refusal.
- **Assigning a field** requires a `mutable` root. Immutability is deep (`E-DECL-4`).
- **An object is a value**: the IR copies at each store.
- **A field in a clause** is `E-CONTRACT-2`.
- **An object is printed where any value is**, by the console and in a template, with the text of the IR. Decided by Fable on 2026-12-20.
- **The shorthand `{ name }` is `{ name = name }`**, read as any read of the name, mixed freely with the other fields, with or without a type. Decided by Fable on 2026-12-20.
- **The lowering** writes the record, a place for a field of a local, a temporary first for any other expression, and an assignment of a place. A path crosses an optional record that the checker proved present: an object narrowed from an optional is the place it is, read, assigned, stored, passed or returned.

**Defaults and readonly fields. Decided by Fable on 2026-12-20.**

- **Defaults belong to the written type.** The expected type supplies them at declarations, assignments, arguments, results and fields. Different defaults give different entries in `Types` and the same record layout.
- **Evaluate each omitted default at creation**, after the written values, in the order of the type. An optional field takes its default before `none`. A supplied field skips its default.
- **A default sees the file's functions and types.** An enclosing local, parameter or another field is unknown (`E-DECL-1`). Check the default once where written, against its annotation if present, and silently again at each use.
- **Refuse a cycle of defaults** where the literal closes it.
- **A readonly field protects its entire value.** Only a method of its type may change it. Every store here copies, so writability does not affect what goes where.
- **Value spreads and `.=`** use the field rules below. Safe field access follows [section 5.21](#521-safe-access).

**Decided while building it.**

- **Cycles use the existing recursive type check** (`E-LEVEL-1`), including a call that needs the signature being resolved. Signatures, written object types and defaults each add a level to the depth of a check. Like a predicate condition, a default can double in size at each step. An omitted field that expands more than `MAXIMUM_DEPTH` defaults gets `E-LIMIT-1`.
- **An optional field without a default may be left out.** Its value is `none`.
- **`W-OBJ-1` is a declaration or a field that writes its type, then a typed literal**: the case the documentation shows. A literal that writes its type where a parameter or a result gives it is not warned: the documentation writes `(start: Integer): Counter => Counter { … }`, since a body after `=>` that starts with `{` is a block.
- **A name of the source is not kept for messages**: a type is named by its fields, and an alias of an integer by the integer type.
- **A literal after a type that is not an object type** (`UserId { … }`, with `type UserId = Integer`) is `E-TYPE-1`.
- **A type declared inside a block is level 2**, as a function declared there.
- **A call of a numeric alias** uses the conversion of its declared type, including its bounds. Calling an object type gives `E-OBJ-6`.
- **A chain of names nests like code.** Resolving a declared type that names another goes one level deeper, so a chain of aliases longer than `MAXIMUM_DEPTH` ends with `E-LIMIT-1`, as a chain of inferred results does.
- **A field assigned marks its local read**: its target is checked as a read, which keeps one path for the narrowing of the root.
- **`{ x }` in an object type is the default `x = x`**. The name on the right follows the usual scope rule for a default.
- **An object that is never `none` beside `none` is `E-CMP-1`**, as an `Integer` beside `none` is, and not the warning of `is none`: “an object beside `none`” in the decision reads as an optional object.

**Structural typing (9c3b). Decided by Fable on 2026-12-20.**

- **An object supplies every expected field by name**, including optional fields and fields with defaults. The rule applies at every depth. Order, extra fields, defaults and `readonly` do not affect acceptance.
- **A field is known by its type alone.** A score in `Integer where self is in 0..=10` fits `Integer` and a `T` fits `T?`. Neither works in reverse.
- **A tuple accepts only a tuple of the same length.** Each item follows the field rule. Even an empty object refuses a tuple.
- **Every expected type uses the rule.** This includes declarations, local and field assignments, arguments, results, literal fields and each way of an `if` or `do`. A store keeps only the destination fields in their declared order. An argument passes as it is.
- **A literal gives exactly the expected fields** after defaults and implicit `none`. Only an existing value can supply extra fields.
- **`==` and `!=` require one direction for the whole comparison.** Either operand's type can accept the other. The direction cannot change between fields.
- **Two ways take the expected type when supplied.** Otherwise use the accepting object type, preferring the first in a tie. The same join serves `if`, `loop` and `??`.
- **Name a missing field** in `E-TYPE-1`, for example “Expected a `{ name: String, age: Integer }` here, but this `{ name: String }` has no `age`”.
- **Object alternatives** use [union rules](#520-unions). [Section 7](#7-level-2) covers constraints and methods, and [section 8](#8-level-3) references to storage.

**Spreads and updates (10b). Decided by Fable on 2026-12-20.**

- **`...source` gives every field of the type of `source`, by name.** The source is any expression of an object type, evaluated once at its place in the written order, and each field is copied as a store copies it. An optional source is `E-OPT-1` unless the facts prove it present; a tuple or any other value is `E-TYPE-1`.
- **A field written after a spread replaces the one it gives, and a later spread the fields of an earlier one.** A field written before a spread that gives it again is an error, `E-OBJ-8`, the code of the previous implementation. A source whose every field is replaced is still evaluated.
- **With an expected type**, every field that a spread gives is a field of that type (`E-OBJ-1`, even through the spread), with a value that goes there as any value goes there. The fields that neither a spread nor the literal gives follow the rule of a literal: the default, `none` for an optional, else `E-OBJ-2`.
- **Without an expected type**, the literal has the fields of the first spread in their order, then each new field where it first appears. A written field that replaces a field of a spread goes where the type of that field is expected, and keeps that type.
- **A source is evaluated once, and its fields are read from it.** `ExpressionKind::Object` holds `ObjectPart::Spread`: the source and the pairs "path in the source, position in the literal". The lowering reads the source as a place, a local where it is and any other expression in a temporary, and each field is the operand `source.field`. Chosen over holding the source in an unnamed local in the checker: that way, the values written before the spread would need unnamed locals too, to keep the written order, and the literal a `do` block; this way costs one variant of the part, about ten lines in the lowering, and no code to keep the order, which `record` already keeps.
- **`target .= { field = value, … }`** takes the place that an assignment of a field accepts, of an object type and not a tuple, never through a `readonly` field, present by the facts when optional. The right side is an object literal written in place, without a type name and without a spread; the shorthand is allowed. Each field exists in the type of the target (`E-OBJ-1`), is written once (`E-OBJ-3`), is not `readonly` (`E-OBJ-10`), and its value goes where the type of the field is expected. `{}` is accepted and does nothing.
- **Every value is evaluated first, from left to right, then the fields are assigned in the written order.** Each store establishes the facts of its field after all the values have been evaluated.
- **In the checked program, an update is the statements that exist**: a `do` block, used as a statement, that declares each value in an unnamed local of the type of its field, then holds one `Statement::Assign` per field. The IR has each value in a temporary, then `target.field = %n`, and nothing else. An update is a statement: where a value is expected it is refused as any assignment is.
- **Not in this task**: the spread of a type in a `type` declaration, a spread in a tuple, an array or a call, `mutates`.

**Decided while building it.**

- **The fields of a literal are checked by one function**, `given_field`, for a literal and for an update: an update is a literal whose expected type is the type of its target, without defaults. Each field of an update then goes through `writable_path`, the check of `target.field = value`, which gives its path. A spread checks each field it gives as the value `source.field` through `Checker::typed`, the check of any value that goes where a type is expected.
- **`.=` assigns fields**, so its target is checked as the target of a field assignment even when it is a local alone: `fixed .= { x = 2 }` on a `let` is `E-DECL-4`, and the target is read, so the facts narrow it as they narrow `fixed.x`.
- **The fields that a spread gives to a literal without a type** are plain: no default and not `readonly`, as the fields that a value gives.
- **A spread of a source with an error gives every field**, so that the literal does not also report them missing.
- **The source and the target that are not objects** say so with one message, `Checker::object_of`: “`count` is an `Integer`, which has no fields: `...` takes an object”.
- **An unknown field of `.=` is `E-OBJ-1`**, as in any literal; the previous implementation said `E-OBJ-5`. A field after a spread with another type, and a source that is not an object, are `E-TYPE-1`, where the previous implementation had `E-OBJ-7` and `E-OBJ-9`.
- **Unnamed locals never clash**: `Body::declare` checks a name already declared in the scope only for a named local, so that an update holds several values in one scope.
- **A source that a later value of the literal assigns is copied once**, whole, into a temporary, by the rule that copies any operand that a later operand assigns.

**Writes.** A [replacement](../packages/checker/tests/cases/field-facts/writes.fa) changes the identity of the field and forgets the facts of its descendants. Siblings and copies keep theirs. A write through an index can also invalidate the affected fields of a loop binding that may designate the same item. It gives no new fact to that binding. Replacing an ancestor during a store gives `EFF001`. [Section 8](#8-level-3) covers explicit references and declared effects.

### 5.19 Tuples

The documentation is [tuples](../documentation/values/tuples.md) (the top, "Accessing elements", "Tuples and objects", "Comparing tuples", "No unit tuple"). The IR is the one of [tuples](intermediate-representation.md#tuples): a record whose fields are named by their positions.

**Accepted.**

| Construct | Rule |
| --- | --- |
| `Tuple<Integer, String>` | A tuple type, written anywhere a type is written: at least two items, each a type that has values. A `type` may name it, it may be optional, it may hold tuples and objects and be held by them. Messages name it `Tuple<Integer, String>`. |
| `(1, "one")` | Each item goes into the item of the expected tuple type, when it has as many, as an argument into its parameter: a literal adapts, a proved integer fits a range, a `T` and `none` go into a `T?`. Without such a type, each item has the type that a declaration without a type gives its value: `(1, "one")` is a `Tuple<Integer, String>`, `(1, none)` is `E-DECL-11`, an item without value `E-DECL-9`. The items are evaluated in the written order. `(value)` is the value itself. |
| `pair[0]`, `line.ends[1].x` | The item, on any expression of a tuple type, at any depth and mixed with fields. A constant integer from zero through the last position selects the item. A nonconstant index gives `E-TUP-2` and an out-of-range constant gives `E-TUP-3`. Both messages show the valid positions. Through a value that may be `none`, `E-OPT-1`. An item read has the type of the item and no fact. |
| `pair[0] = value`, `line.ends[1].x += 1` | On a `mutable` local, as a field is assigned. An item of a `let` or of a parameter is `E-DECL-4`. |
| A tuple | A value: a local, a parameter, a result, the value of an `if`, a `do`, a `loop`, an optional. A store copies it. |
| `pair == other`, `maybe != none` | As for objects, one tuple type must accept the other, item by item and deep. Different lengths or incompatible item types give `E-CMP-1`, `<` and the other orders `E-CMP-2`. |
| `console.log(pair)`, `"{pair}"` | As any value, with the text of the IR: `(1, "one")`. |

**Refused.**

| Construct | Code |
| --- | --- |
| `Tuple<Integer>`, `()` as a value | `E-TUP-1`; `Tuple<>` is a syntax error |
| `pair.0` | `E-TUP-4`, from the parser |
| `let pair = 1, 2` | `E-TUP-5`, which shows the parentheses |
| `=> { x = 0, y = 0 }` | `E-OBJ-14`: braces after `=>` are a block, whose statement is `x = 0, y = 0`. The message asks for the type before the braces, like `Point { x = 0, y = 0 }` |
| A tuple where an object is expected, an object where a tuple is expected, a tuple compared with an object | `E-TYPE-1`, `E-CMP-1`: the names of their fields differ |
| `Pair { … }`, `Pair(1, 2)` for `type Pair = Tuple<…>` | `E-TYPE-1` (not an object type), `E-OBJ-6`, which shows the parentheses |
| `let (a, b) = pair`, `for (a, b) in` | [Binding patterns](#75-binding-patterns) select tuple positions. |
| A tuple pattern in `when` | `E-WHEN-5` |
| An index of a scalar such as an integer | `E-TYPE-1`. Strings, arrays and byte sequences use [sequence indexing](#524-arrays). |

**The checked program.** Nothing new. A tuple type is `Type::Object` of the fields `0`, `1`, … in `Types`, which `Types::is_tuple` recognizes: a name of the source never starts with a digit. A literal is `ExpressionKind::Object` with the position of each item, an item read `ExpressionKind::Field`, an item assigned a position of the path of `Statement::Assign`. The [lowering](lowering.md#3-expressions) writes the record of the IR whose fields are named by their positions, which is the tuple of the IR, with no line of its own.

**Tuple paths.** `Types` stores a tuple by its item types in order. Stores, joins, optionals, equality and printing use the object rules. The constant position of an item selects a field. Its [narrowing](../conformance/level-1/field-facts/paths-and-bounds.fa) lasts until a write to that item or a prefix of its path. An array index can select a different item on the next read, so this rule only covers tuple positions.

**Where it has a line of its own.** `object_name` names a tuple by its items, `constructor_call` shows parentheses, `written_type` sends `Tuple<…>` to `tuple_type`, an object literal never takes a tuple type as its own (so `{ x = 1 }` where a tuple is expected is the plain `E-TYPE-1`), and `syntax::place_root` crosses `[…]` as well as `.` to find the local an assignment changes. `syntax::view` tells `(a, b)` from `a, b`, which loses its parentheses only there.

**Decided by Fable on 2026-12-20.**

- **A tuple type is an object type whose fields are named by their positions**, `0`, `1`, … in order, held by `Types` like any object type. Everything an object does, a tuple does by the same code. A tuple is never an object and two tuples of different lengths are different types: the names differ. The lowering gives the IR the record with those names.
- **Only the written forms are new**, each where the form of an object is written or read: the type `Tuple<…>` with at least two items and its name in messages; the value `(…)`, each item checked like a field of an object literal, in the written order, with the number of items expected; `()` keeps its diagnostic and `(value)` stays a parenthesized expression; an item `pair[0]` with a constant integer index, at any depth and mixed with fields; `pair[0] = 2` and `pair[0] += 1` on a `mutable` local.
- **Tuple patterns in tests** remain distinct from bindings. The checker also keeps tuple and ordinary object types separate.

**Decided while building it.**

- **A literal with another number of items than the expected tuple type is checked without it**, then refused by `E-TYPE-1` as any value of another type: “Expected a `Tuple<Integer, Integer>` here, but this is a `Tuple<Integer, Integer, Integer>`”. No count of its own.
- **Commas without parentheses are not a tuple** (`E-TUP-5`). The documentation writes every tuple value between parentheses. The parser reads `a, b` as a tuple anywhere, and so `=> { x = 0, y = 0 }`, a block, holds the tuple `x = 0, y = 0`: when an item is an assignment, the error is `E-OBJ-14`, the code the previous implementation gave this mistake.
- **`Tuple<>` is a syntax error** of the parser, which refuses an empty `<>`.
- **[Tuple positions](../conformance/level-1/tuples/constant-positions.fa)** use the [closed integer expressions](#51-sized-and-ranged-integers) of type bounds. A read and a write select the same field at check time. The receiver still runs once. A call in the index is refused even when its declared result range contains a single integer.
- **`E-DECL-4` keeps its message**, which speaks of fields, for an item of a `let` too.

**Patterns.** A tuple pattern in `when` or `is` gives `E-WHEN-5`. Destructuring in a binding or a loop uses [section 7.5](#75-binding-patterns).

### 5.20 Unions

The documentation is [anonymous unions](../documentation/types/unions.md#anonymous-unions) and [narrowing](../documentation/control-flow/conditionals.md#narrowing).

**Decided by Fable on 2026-12-20.**

- **The type.** `Type::Union(UnionId)` names a list held once in `Types`. `Types::union` flattens unions, drops `Never` and duplicates, and orders the alternatives with `None` first. One alternative gives itself. Each stored list has at least two alternatives, each with values.
- **The facts.** A union place names the position of its alternative, counting from zero. For the union of `None` and `T`, 0 means `none` and 1 means a `T` ([section 5.16](#516-narrowing-and-)).
- **A read.** For each position `p` in the interval, `Checker::local_value` calls `prove_condition` on “the position is `p`”. The read gives the union of the alternatives that survive this test (`Always` or `Unknown`). A [remembered test](#59-a-test-that-the-facts-remember) can exclude a middle position. Numeric payloads and literal tests carry additional facts for the current value.
- **A write or test.** `Value::saved` gives one alternative its exact position, the same union its own side, another union the interval spanning its alternatives in the destination. `Types::has_one_value` recognizes `None`, string literals and [members without data](#523-named-unions). Equality with any such alternative tests its position alone. The alternative that holds the compared value decides this. When `String` holds the literal, a failed comparison leaves other strings possible.
- **What goes where.** `Types::accepts` checks every alternative of a given union against the expected type. An expected union accepts a value when one of its alternatives accepts it.

**Unions by kind (13d). Decided by Fable on 2026-12-20.**

1. **Written alternatives.** The checker groups alternatives by kind. Numbers can occupy two [runtime kinds](../conformance/ir/level-1/numeric-kinds.ir). The others are Boolean, string, bytes, tuple or array, object, `None` and a distinct tag for each [named union member](#523-named-unions). The checker removes duplicate alternatives and integer ranges contained in a range of the same kind. Disjoint ranges retain their positions. Partially overlapping ranges of the same kind, distinct tuple types or indistinguishable records give `TY040`.
2. **Names.** Diagnostics put `None` last, as in `Integer | String | None`, and write a pair with `None` as `T?`.
3. **Positions.** A write, a test and a read follow the rules above for any number of alternatives. A literal or arithmetic operation gets the expected alternative of its kind. This also supplies the fields of an object literal and the item types of a tuple.
4. **Type patterns.** `value is T` matches the alternatives that `T` accepts. The two outcomes narrow the local, including through `is not`, saved tests, early exits and loops. A test decided by the type gives `W-CMP-1` or `E-CMP-7`, including on a plain value. A type testing part of an integer alternative, such as `Int8` on `Integer | String`, tests the payload bounds after selecting the integer kind.
5. **The checked test.** `ExpressionKind::Is` holds the local and its exact alternative. An alias that accepts several alternatives gives the same short-circuit `or` as a list of patterns. Testing `None` and string literals uses equality with the constant. A member pattern uses its own tag, including for a member without data.
6. **Coverage.** [`when`](#517-when) and `is` share `pattern_test`. Each alternative starts with all its values. A type pattern covers it at once. Integer ranges and literals remove intervals, including 0 and 1 for Booleans. An enumeration starts with only its declared member values in the same integer set. String and float literals compare by value for repeated branches. A literal uses equality directly. A range tests the integer alternative before evaluating its bounds. A missing alternative gives `E-WHEN-1`, and a repeated branch warns `W-WHEN-1`. An `else` handles what remains.
7. **Operations.** Printing, stores, arguments and results take unions. Equality requires one type to accept the other, with the usual exception for integer ranges. A field available on every surviving record can be read directly. Other operations require a suitable alternative or a proof that excludes `none`.
8. **Two ways.** Without an expected type, `if`, `when`, `loop` and `??` keep the [accepting type](#518-types-and-objects) for two objects or two tuples, preferring the first in a tie. For instance, `{ name: String }` accepts `{ name: String, age: Integer }` and is their join. Distinguishable objects with no accepting type keep both alternatives. Different kinds form a union. A way that never completes contributes nothing. Integer literals still adapt to the other integer alternative. `Int8` with `Int16` gives `Int16`, and `Int8` with `UInt8` gives `TY040`. An annotation can give both ways a common type. The left way of `??` contributes every alternative except `None`.
9. **[Lowering](lowering.md#3-expressions).** A scalar operand narrowed to one alternative goes through a store. A narrowed object, tuple or tagged member keeps its place for field and item reads and writes.
10. **Contracts.** A type pattern in a clause or predicate gives `E-CONTRACT-2`. The [condition language](contracts.md) supports presence tests and numeric constraints.

**Decided while building it.** A read narrowed to a smaller union keeps the original side and positions for subsequent tests. A join remembers an excluded interior position when both paths exclude it. Otherwise `value is Integer or value is String` on `Integer | Boolean | String` would put `Boolean` back between the two positions. When literals or ranges finish an alternative, the condition also records that its remaining values match. A write to a different union keeps the origin when all positions stay the same, and otherwise keeps the interval spanning the destination positions.

**[Integer alternatives](../conformance/level-1/integer-unions/).** An integer literal used as a type denotes a singleton range. Each disjoint range keeps its own position for narrowing and its own remaining intervals for exhaustiveness. A store must account for the gaps. A checked branch may choose between two valid alternatives even when the interval spanning both includes a gap.

The checker tracks two independent facts for a local holding an integer union. Its position says which alternatives are possible. Its integer payload has a numeric interval, identified by the current assignment of the local. Reassigning the local invalidates the old projection. For instance, inside `if value is Int8` on `Integer | String`, the position selects `Integer` and the payload fits `-128..=127`. A test covering a whole alternative excludes that position on the negative path. `Condition::Covers` keeps this exclusion separate from the comparison itself. For instance, on `0..=9 | 20..=29`, a successful test of `0..=23` proves the upper bound even when the value belongs to the first alternative. Failure excludes the first alternative and gives a lower bound of 24. Comparisons, arithmetic and a store into a plain integer use the numeric payload, never the position index.

The [lowering example](../packages/lowering/tests/programs/integer_unions.ir) shows one integer representation spanning several disjoint intervals. Bound comparisons follow a kind test when the subject may hold another kind. The IR needs no set of intervals. A wide hull may span the signed minimum and the unsigned maximum at 128 bits.

An explicit `Integer | Int64` or `Int32 | Int64` and the [inferred result](../conformance/level-2/methods/integer-alternatives.fa) of a common field, a method or two typed branches keep the two [storage kinds](../documentation/types/unions.md#members-must-be-distinguishable), even for matching bounds on the [native target](../packages/lowering/tests/programs/integer_representations.native.ir). A scalar store prefers the representation of the operand if that part of the union covers its interval. Otherwise the other representation must cover the interval. An untyped literal starts as an ordinary integer. Arithmetic applies the same choice to the result interval. When a check is still necessary, the result uses the wide alternative if any operand has a wide base. A typed store preserves the distinction when a conversion would otherwise leave a bare constant. In such a union a type pattern selects the storage kind, then checks the bounds. A literal pattern, a range pattern or equality checks the numeric value across both kinds.

An ordinary number and a wide number can also differ in domain, as in [`Float | UInt64` or `Integer | BigInt`](../conformance/level-1/integer-unions/numeric-kinds.fa). A [large flag set and an enumeration](../conformance/level-1/integer-unions/named-numbers.fa) can coexist when their runtime kinds differ. Only fixed integer alternatives use numeric equality across the two kinds. Other domains keep separate identities.

**[Anonymous objects](../packages/checker/src/object_unions.rs).** Two alternatives can be distinguished if each requires a field absent from the other, or if a common field holds disjoint sets of string or integer literals. Optional fields alone cannot discriminate. A literal gets its context from field names and written discriminants before the checker evaluates its values. A value satisfying two alternatives gives `TY041`. An explicit choice selects the alternative.

A [store into a wider union](../packages/checker/src/record_stores.rs) records the selected object with `ObjectAlternative`. A required representation change inside another record or an array rebuilds that value once. [Inferred joins](../conformance/level-1/unions/joined-objects.fa), including loop exits, follow the same rule. Converting a `copy` [copies the parts that the new value keeps](../conformance/level-3/moves/converted-collections.fa), so its source stays whole.

A [common field](../conformance/level-1/unions/common-fields.fa) can be read from anonymous objects or from record-bearing members of a named union. Compatible paths use one shared field step. Otherwise the checker holds the receiver once and joins the results of reading each alternative. A write requires the same field type and permission to write on every alternative. An equality or pattern test on a [saved discriminant](../conformance/level-1/unions/saved-discriminants.fa) narrows the owner while it holds the same value.

**Written unions and joins. Decided by Fable on 2026-12-20.** `Types::normalized_union` shares flattening, ordering and duplicate removal. `UnionSource::Written` compares records for identity. `UnionSource::Join` uses structural acceptance in both directions, as decided in 9c3b.

**String literal types (13b).** The documentation is [what a type is](../documentation/types/declaring-types.md#what-a-type-is), [inferred types](../documentation/types/declaring-types.md#inferred-types-and-known-values), [anonymous unions](../documentation/types/unions.md#anonymous-unions), the [tests that narrow](../documentation/control-flow/conditionals.md#tests-that-narrow) and [exhaustiveness](../documentation/control-flow/conditionals.md#exhaustiveness). Each point below is decided by Fable on 2026-12-20.

1. **A string literal written where a type is written is a type with one value**: `type Greeting = "hello"`, `direction: "north" | "south"`, a field `kind: "circle"`, a tuple item, `Direction?`. `Type::Literal(LiteralId)` names the string, held once in `Types` as the lists of unions are, so `Type` stays `Copy`. Its kind is the string. An integer, float or Boolean literal type (`type Answer = 42`) keeps `E-LEVEL-1`.
2. **In a union**, alternatives of one value are told apart by their values, so a union holds as many literals as are written. `String` absorbs them (`"north" | String` is `String`), the same literal twice is one alternative, and literals with other kinds are a union like any other (`"auto" | Integer`, `"none" | None`). `Types::normalized_union` needs nothing new: `String` accepts a literal. `Checker::union` lets two alternatives of one kind stand when both have one value.
3. **What goes where.** A literal type goes where `String` is expected and where a union that holds it is; `String` does not go where a literal type is (`E-TYPE-1`). A string literal where a type that holds literals is expected takes its literal type, as an integer literal takes the expected integer type: another literal there is `E-TYPE-1`, ``"goodbye" doesn't satisfy `"hello"` ``. A template, a concatenation and every computed string are `String`.
4. **Without an expected type a literal keeps its base type**: `let status = "ready"` is a `String`, and so is `if flag { "yes" } else { "no" }`. An immutable binding also remembers the exact text of its literal or immutable alias for a later store. A declaration that writes a literal union has that type, whatever its value: as for `let sum: Integer? = 0`, only an assignment or a test gives the facts its position.
5. **Operations.** `Checker::present`, which every operation calls on its operands, is the one place where a value of a literal type, or of a union of literals alone, becomes a `String` operand: concatenation, orders, `-` and `not` (which then refuse a `String`). Templates, printing and equality take any value. A union with another kind still needs narrowing (`E-NAR-1`).
6. **Narrowing and tests.** A literal alternative has a position like any other. A string literal beside an operand whose type holds literals takes its literal type (`Checker::adapted`, the rule that makes an integer literal a float beside a float, now applied to every operand of a comparison), and equality with an alternative of one value tests its position alone, as `== none` did: `direction == "north"`, `!=`, `is`, `is not`, alternatives and branches of `when` narrow both ways, through saved tests and early exits. `alternative_test` tests a literal alternative by equality with its string, so `is Vertical` on `Direction` is the `or` of two equalities. A literal pattern that the type cannot hold keeps `E-CMP-7`, `E-WHEN-3`, `W-CMP-1`.
7. **Coverage.** A literal alternative starts with its one value and its literal covers it, so `when` needs no `else` once every literal has its branch. A missing one is named: `` `"west"` is not handled ``. A repeated literal warns `W-WHEN-1`, an `else` after all of them `W-WHEN-2`.
8. **[Lowering](lowering.md#3-expressions).** A literal type is `String`, and the literals of a union are its one `String` alternative. A literal alternative is tested by `equal` with its string, never `is`.
9. **[Narrowing an open string](../conformance/level-1/literal-types/open-string-tests.fa).** Equality, a literal pattern, an alias of literal types and membership in a literal array share the same position test. One extra position represents any other string. Excluding that position gives the finite set of literals, including their UTF-16 lengths. A failed comparison still permits other strings. A saved Boolean keeps this proof until the source is assigned again. Boolean and float literal types wait for level 2.

**Decided while building it.**

- **A string literal beside a literal type that does not hold it is `E-CMP-1`**: `direction == "up"` compares a `Direction` with the literal type `"up"`, as `5 == none` compares two types, where it was a `String` that compares with any `Direction`. The test is never true, as `direction is "up"` is (`E-CMP-7`).
- **`Types::holds` finds the alternative of a value**: the alternative itself, or one of its kind with more than one value. A store, a position, a literal pattern and the condition of an equality use it. A computed `String` beside a union of literals is in no alternative of its own and its equality gives no condition.
- **`present` returns the operand as the operation reads it**, so the callers keep the value it gives; `object_of` returns the value with its object type.
- **The message names the literal as the documentation writes it**, between double quotes, without escapes. The checked type order puts literals after numbers and before tagged members, as in `Integer | "auto" | Signal.Stop`.

### 5.21 Safe access

The documentation is [optionals](../documentation/values/optionals.md) ("Safe access", "Fallback values", "Optionals and errors"), without methods, `start` and `await`.

**Accepted.**

| Construct | Rule |
| --- | --- |
| `left?.field` | `left` is any expression whose type is an optional of an object. The value is `none` when `left` is `none`, else the field of the value it holds. Its type is the type of the field made optional once: a `String` field and a `String?` field both give `String?`. |
| `user?.address.city`, `user?.pair[0]` | The chain on the right of `?.` is guarded as a whole, to the end of the written path: it is read only when `user` holds a value. Its steps are the reads of a field and of an item of a tuple. The result is optional once, whatever the length. |
| `user?.address?.city` | A second `?.` reads the rest of the chain in the same way on the step before it, `address`, which must be an optional. The value and the type are those of one guard. |
| `findUser(12)?.name` | `left` is evaluated once: a local is read under its own name, any other value is held in an unnamed local, as the subject of `when`. |
| `user?.name ?? "anonymous"`, `user?.name == none`, `"{user?.name}"`, `console.log(user?.name)` | A safe access is a value of an optional type like any other. |

**Refused.**

| Construct | Code |
| --- | --- |
| `?.` on a value that is not optional by its type, narrowing included: `plain?.name`, `none?.name`, `user?.name` after `if user is not none`, the second `?.` of `user?.home?.city` when `home` is not optional | `E-OPT-3`, whose message says to write `.`, or that the value is always `none` |
| An optional step without `?.`: `user?.address.city` with `address: Address?`, `(user?.address).city` | `E-OPT-1`, whose message proposes `?.` (parentheses end a chain, as in JavaScript) |
| A field that the object does not have | `E-OBJ-5` |
| `user?.name = "x"` | `E-DECL-3`: `?.` gives a value, not a place |
| `user?.greet()` | Check the method on a present receiver. Skip the arguments when absent. |
| `?.` in a clause or a predicate | `E-CONTRACT-2`, as any field |
| `user?.name` as a statement | `W-DO-1` |

**The checked program.** Nothing new. `user?.name` is an `ExpressionKind::If` whose condition is `user == none`, the comparison that `is none` and `??` build, whose first block gives `none` and whose second reads the path on `user`, narrowed by the test as any read after a test. A left side that is not a local is a `Do` block that declares an unnamed local first. A second `?.` is the same `if` inside the second block, on the step read. The [lowering](lowering.md#3-expressions) does not change.

**Where it takes the path of other code.** `syntax::view` gives a chain that a `?.` starts one `View::SafeAccess`: the parser nests `user?.address.city` as a read of `city` on `user?.address`, and `a?.b?.c` as one node, so the view walks the chain from its end down to its last node of `?.`, whose left side is the code before it. `Checker::held` holds `left` once, as it holds the subject of `when` and `is`. `alternative_test` builds the test, `Body::split` and `Body::rejoin` give the read its narrowing, as `??` does for its right side. Each step is `Checker::step`, which `a.b.c` uses too: the field of `Checker::field` and the item of `Checker::item_of`, each after `Checker::present`. The refusal of a value that is not optional is `Checker::optional_operand`, shared with `??`. The type is `Checker::optional` of the path.

**Decided by Fable on 2026-12-20.**

- **`left?.field`** takes any expression whose type is an optional of an object, or of a tuple when an item follows. The value is `none` when `left` is `none`, else the field of the value it holds, and its type is the type of the field made optional once.
- **`?.` on a value that is not optional by its type is an error** (`E-OPT-3`), narrowing included, and the message says to write `.`.
- **The chain on its right is guarded as a whole**, and its steps are a field and an item of a tuple. An optional step needs its own `?.` (`E-OPT-1`, whose message proposes `?.`). `user?.address?.city` is two safe accesses, with the value and the type of one guard.
- **`left` is evaluated once. A safe access is a value and never a place.**
- **A safe access teaches nothing** and has no fact of its own: its value is known by its type. Reading `user` in the chain is a read of the local.
- **The checked program is an `if` on `left == none`** with `left` held once as the subject of `when` is held, so the lowering does not change and the IR has no new operation.
- **Lowering** records the conditional evaluation of all remaining accesses and calls in the chain.

**Decided while building it.**

- **The second `?.` of a chain tests the step before it, not the optional result of the first.** `user?.home?.city` is `E-OPT-3` when `home` is not optional, as the decision on two `?.` asks, so a second `?.` is checked inside the first one, on the value of the step it follows, and nests one level deeper.
- **Parentheses end a chain**, as in JavaScript: `(user?.address).city` reads `city` on an optional and is `E-OPT-1`.
- **The message of `E-OPT-1` on `.` proposes `?.`** wherever `.` reads a value that may be `none`, not only after a `?.`: the advice holds for `user.name` too.
- **A call through `?.`** resolves against the present receiver. See the [safe-access cases](../conformance/level-2/methods/safe-access.fa).

**Limits.** A test of `user?.name` does not establish a fact about a later field read. The [JavaScript presentation](javascript-output.md#4-presentation) can fold a guarded read back into optional access when its operands permit it.

### 5.22 Enumerations

The documentation covers [enumerations](../documentation/types/enumerations.md), [conversion to an integer](../documentation/types/type-conversion.md#enumerations-and-fields) and [patterns](../documentation/control-flow/conditionals.md#when).

**Accepted and refused. Decided by Fable on 2026-12-20.**

- **A declaration creates a type.** Only a `type` declaration can define an enumeration. Each `type Color = Enum { red, green, blue }` gives `Types` a new entry with the declared name and the members in order. A second declaration with the same members gives another type. `type Tint = Color` names the first. Members have distinct names. Their values are either their positions from zero or distinct non-negative integer literals written on every member.
- **A member is also a type.** `Color.red` and `Tint.red` denote the same singleton. A value has no such field (`color.red` gives `E-OBJ-5`). An expected enumeration supplies the declaration for `.red`. The destination still checks that it accepts this member. Either side of `==` or `!=` can supply the declaration to the other.
- **A subset retains its declaration.** `EnumerationId` holds the declaration index and bounds, with an optional index into a table of sorted member values. The union of two selections from one declaration occupies one alternative. Repeated members disappear, and all members together give the declaration. A subset alias lists and parses its selected members in declaration order. The lowering always reads the complete declaration.
- **An unannotated place infers the enumeration from a member literal.** `mutable light = Light.red` can later hold `Light.green`. A copy of a value with a declared subset keeps that subset. An explicit destination accepts a selection from the same declaration if the remaining possible members all belong to it. Each branch proves its destination before the join, since the interval alone can include a gap.
- **The facts see an integer.** `Interval::of_type` takes the smallest interval containing the selected members. A member literal is an `ExpressionKind::Integer` with its exact interval. A join keeps exclusions common to both paths by visiting declared values inside the interval. This keeps `green` excluded after testing `red` or `blue` even with widely separated pinned values.
- **Equality compares values of the same enumeration**, optional or present. A union tracks the position of the alternative and its integer payload separately. A failed comparison rules out a member once the value is known to hold that enumeration. Arithmetic and ordering require an explicit integer conversion.
- **A pattern always names the type.** `Color.red` in a `when` or after `is` takes the literal path, including in an alternative. The comparison must be possible by type. An integer or a member of another enumeration gives `E-WHEN-3` or the decided test of [section 5.17](#517-when). Coverage starts with the `IntegerSet` of selected member values, so gaps between pinned values need no branch. A subset pattern tests its common members with the subject. Exhaustiveness also accounts for members excluded on entry. The first uncovered integer names the missing member, as in “`Color.blue` is not handled”.
- **An integer conversion must fit.** `Integer(status)`, `UInt8(status)` and `(Integer where self <= 200)(status)` use the conversion call of `Float(value)`. If the interval alone is too wide, the checker asks which member values the facts still allow. For `Enum { archived = 70000, pending = 0, active = 200 }`, an early return on `archived` leaves only 0 and 200. The conversion keeps the value's origin.
- **Printing gives the member name.** Both consoles and templates accept a member alone, optional, in an object or in a tuple. An absent value prints `none`.
- **Ordinary type rules apply.** The same `accepts`, join, narrowing and `??` rules serve enumerations, including inside records and tuples. A different enumeration where a `Color` is expected gives `E-TYPE-1`.
- **The [lowering](lowering.md#3-expressions)** gives the IR the member list and the integer constants. Conversion to an integer is a store.

**Decided while building it.** An empty definition and an anonymous one give `E-TYPE-1`. Repeated names use `E-DECL-2`. Pinned literals obey the target's `Integer` bounds. An unknown member or a missing qualifier uses `TY084`. A local can shadow a type in an access. The parser recognizes the leading dot of an expression after `return`, `break` and `??`.

**[Listing and parsing members](../documentation/types/enumerations.md#iterating-and-converting).** `Color.members` gives an ordinary `Array<Color>` in declaration order. The checker knows its length, so a valid constant index needs no check. Each read gives a value with the usual array copy rules. A declared member named `members` or `parse` takes precedence in a property read. `color.toString()` uses the ordinary text conversion and gives the member name.

`Color.parse(text)` holds its argument once and searches the member names by exact string equality. The declaration position returned by `indexOf` selects the corresponding item of `Color.members`. The two arrays share their order, so the index is in bounds even for sparse pinned values. A miss takes the same [typed failure path](../packages/checker/src/parsing.rs) as a number parser and throws `ParseError` with the original input. A nonreturning argument leaves before either step.

**Contracts.** A clause or predicate can test an optional enumeration against `none` and pass parameters through. A direct test of a member remains outside the [condition language](contracts.md) (`E-CONTRACT-2`).

### 5.23 Named unions

The documentation covers [named unions](../documentation/types/unions.md#named-unions), [matching](../documentation/types/unions.md#matching-a-union) and [equality](../documentation/operations/logical.md#equality).

**Decided by Fable on 2026-12-20.**

1. **A declaration creates its members.** Only a top-level `type Shape = Union { Circle = { radius: Float }, Labelled = String, Point }` defines them. As for an enumeration, resolution runs once and checks distinct names. Each `Type::Tagged` identifies one entry in `Types`, with the union name, member name and optional data type. The declaration names the result of `Types::union` on those alternatives. A second declaration creates distinct members. An alias names the same type. A single member stands alone and displays its qualified name.
2. **Each member has its own kind.** [Section 5.20](#520-unions) flattens, orders and joins the alternatives of `Shape | Other`, `Shape | String` and `Shape?`. Even members with identical fields stay distinct.
3. **Messages name a complete set** as `Shape`, or `Shape?` with `None`. A member prints as `Shape.Circle`, and a subset lists its alternatives.
4. **A qualified member is a type** wherever a type is written, including a field, parameter or result. The member names introduce no unqualified names, even inside their declaration.
5. **The data determines the construction.** An object takes braces, including the usual defaults, shorthand and spreads. A literal member takes its qualified name alone or its literal in context. Other data takes one argument of its type in parentheses. A member without data takes its qualified name alone. Each form gives the member type. The diagnostic of a wrong form shows the right one.
6. **An inferred declaration takes the union.** The initializer supplies the exact position, so a read still sees the member until a write or join changes the facts. An explicit union annotation starts with the whole range as in section 5.20.
7. **A member goes into every union containing it.** When an object is expected instead, an object-bearing member supplies its data for the usual structural check. The same selection precedes field access. Neither a plain object nor other data supplies a member. A member carrying other data cannot supply that type directly.
8. **A member pattern tests its alternative.** The type pattern of section 5.20 gives both outcomes of `is`, alternatives with `|`, coverage and the first missing member of a `when`. A foreign member or an unqualified member name that names no type cannot match.
9. **A binding names the matched part.** It follows the [reference rules](#local-references) unless its value is loaded, like a number. After one qualified member pattern, `Shape.Circle as circle` gives `circle` the member type when its data is an object. For all other data, `Shape.Labelled as text` gives the data itself, here a `String`. Only a binding can read such data. A member without data gives `E-TYPE-1`. Bindings after other patterns follow [section 5.17](#517-when). A destructuring pattern reads the same narrowed value. `as` after `is`: `E-CMP-10`, from the parser. The parser also refuses a guard (`E-WHEN-4`) and `else as` (`E-WHEN-6`).
10. **Equality requires one type to accept the other.** Projection to an object is a store, so a member cannot compare with its data. A member without data or with a literal definition has one value, so equality tests its position exactly by the rule of [section 5.20](#520-unions). A pattern tests the tag directly. This avoids constructing a value for the comparison. Members have no order.
11. **A field of a narrowed mutable member is writable** under the same rules as an object field, including `readonly`.
12. **The [lowering](lowering.md#3-expressions)** writes the qualified tag, tests the tagged alternative and selects its data in place. Printing keeps the full tag except for literal members.
13. **Common fields** follow [section 5.20](#520-unions). Generics, user methods and destructuring retain the identity of each alternative. Testing a member in a clause or predicate gives `E-CONTRACT-2`.

**Decided while building it.** An empty or anonymous definition gives `E-TYPE-1`. Except for a literal, construction needs the qualified member name even for a single alternative. Object aliases take braces like inline objects. Tuples take parentheses. An exact tagged alternative wins over a possible object projection. A spread keeps a path per supplied field so that the field can itself supply its data. A branch binding uses the [matched place](../conformance/level-1/named-unions/a-binding-designates-the-data-of-its-subject.fa) and a write to the subject invalidates it. A flat value [is loaded](../conformance/level-1/when/a-binding-loads-a-matched-number.fa) when the pattern matches. A failed store to a union local leaves every position possible. Otherwise the first pass of `shape = when shape is { … }` in a loop could reject the later rounds' members and keep the starting position forever. Every pass uses the same rule.

**Literal members.** The checker checks the declaration’s literal once, using the target’s usual bounds. Its [runtime value](../documentation/types/types-at-runtime.md#union-tests) prints as the literal itself. Two members of one declaration cannot share a literal (`TY051`). The check compares values within each literal kind, so `0x1` and `1` coincide, as do the floating zeros and equivalent percentages.

- `Hello = "hello"` supplies the data when writing `Greeting.Hello`. Extra arguments give `TY054`. In a store or comparison the literal can select the same member when the surrounding type expects it. A plain alternative accepting the literal wins. When two different unions accept the literal, qualify the member. A computed `String` cannot supply a literal member.
- A literal pattern selects the same alternative as its qualified name. Both share the tag test, coverage, narrowing and the data available to `as`. An explicit string literal type keeps its exact text. An integer payload keeps its exact range.
- A [transparent tag](intermediate-representation.md#tagged-types) preserves nominal identity. Two different named unions can thus put the same literal in a wider union, and a member can live alongside its plain value. Strings still take quotes inside arrays and records. An [error](../documentation/values/errors.md#the-error-type) instead keeps the qualified name before the literal data so that `Error.toString()` identifies the failure.

### 5.24 Arrays

The language specifies [arrays](../documentation/collections/arrays.md) and [range analysis](../documentation/values/numbers.md#range-analysis). The [IR](intermediate-representation.md#arrays) supplies the value operations.

**Decided by Fable on 2026-12-20.**

1. **Type and stores.** `ArrayId` pairs an item type in `Types` with its storage. Dynamic, growing and inline arrays share the tuple kind. Two distinct arrays or an array and a tuple in a written union give `TY040`. Bytes have their own kind. A typed store checks storage and applies the field rule to each item, including structural conversions of records. A context can supply the missing item type and storage of an empty array. The active engines preserve copies. Ownership checks follow at level 3.
2. **Literals.** A list literal takes the expected array type, including the array alternative of a union. Each item takes its expected type like a function argument, recursively. Otherwise `Checker::join` joins the items in order as it joins branches. Thus `[1, "a"]` has type `Array<Integer | String>`, `[1, 2.5]` gives `TY040` and `[]` contributes no item to a join.
   **Items that an `if` or a `for` adds** (`list_items.rs`). The checker reads the `if`, the `for` or the `when` of a list as the statement of the same form, with `Wants::Item`. The value of a block is then an `Item`, an expression that only the checker knows. When every item is a single value the literal is an `Array` of them. Otherwise an unnamed local starts empty and each `Item` becomes the code that adds it: a `push`, a `put`, or an `append` for a spread, and a loop where each item of the spread needs code of its own: an entry of a table, a conversion of a record. So lowering, ownership and the engines see only a list filled by ordinary code. The type is known after the last item, which is why the items are placed at the end.

   The bounds of the length follow the code: the sum of the items, both ends of the branches of an `if`, and the rounds of a `for` times what a round adds. They stay between 0 and 2⁴⁸. `break` and `continue` that target such a `for` are `E-LOOP-12`, and a block without a value is `E-DECL-9`.
3. **Length.** The value of a plain array local in the [facts](#61-one-form-of-fact) is its length. `items.length` reads that side as an `Integer`. The range is 0 through 2⁴⁸, exact for a literal. A copy names the same value and a whole assignment writes a new side. Parameters and call results start with the range, subject to their contracts. A change in length writes the same place. Guards, saved tests, early exits, range loops, clauses and predicates all use the usual integer relations.
4. **Read.** Evaluate the array, then its signed index, each once. The index can [change the length](../conformance/level-3/references/held-receivers.foreign.fa) of the array, which is read after it. Check the original index against this length before converting a negative index to a position. A successful read gives the item type. See the bounds below.
5. **Comparison and printing.** For `==` and `!=` one array type must accept the other. The IR compares the lengths and the items in order. Length alone cannot establish equality. Ordering gives `E-CMP-2`. The console and templates use the same bracketed form with quoted strings, as in `["Ada", "Grace"]`.
6. **[Lowering](lowering.md#3-expressions).** `Array<T>` keeps its item type in the IR. `ExpressionKind::Array` supplies the operands of `array(…)`, `Length` gives `length(items)` on a plain array and `Index` adds a proven step to a place.

**Item assignment. Decided by Fable on 2026-12-20.** An item is a place. `scores[1] = 95`, `scores[index] += 1`, `points[index].x = 4`, `pairs[index][0] = 1` and `points[index] .= { … }` use the same path as a field assignment. A path can mix field positions and indices at any depth. The target is checked as a read, including both bounds at each index. A `let` or parameter gives `E-DECL-4` and a readonly field on the path gives `E-OBJ-10`. Evaluate the array and each index once, in order, before the value. A computed or mutable index is held in an unnamed local for the read and every write. Assigning an item writes no length fact.

**[String lengths and iteration](../documentation/values/strings.md#iterating-over-a-string).** A plain string names its UTF-16 length in the same facts as an array. A literal gives an exact count. Concatenation and interpolation add the intervals of their parts. A literal union keeps its alternative position until an operation reads it as a string, when the possible lengths of its literals give the interval. Equal lengths alone cannot decide string equality.

[String indexing](../documentation/values/strings.md#indexing) uses the same bounds and negative offsets as array reads. `text[i]` reads a string of length one, even at either half of a surrogate pair. `text.codeUnitAt(i)` reads the corresponding integer from 0 through 65535. Both need a proof or a handler for `IndexError`. A miss through `text.get(i)` gives `none`. String items cannot be assigned, including through a mutable field or array.

A string loop holds the original text once, even when the body assigns another string to its source. Each round reads an immutable code point of width one or two and adds that width to the index. The resulting position cannot pass the original length. A lone surrogate occupies one unit.

**[String operations](../documentation/operations/string.md).** The checker resolves each method and its argument types. [Case changes, trimming, graphemes, code points and well-formedness](../conformance/level-1/strings/unicode-operations.fa) preserve the distinction between code units and characters. [Splitting, joining and replacement](../conformance/level-1/strings/split-and-replace.fa) use literal text. [Padding and repetition](../conformance/level-1/strings/padding-and-repetition.fa) take integer arguments. Repetition requires a nonnegative count. Padding leaves a string unchanged when the requested length is smaller. The IR records the operation and evaluates each argument once.

**[Array membership](../documentation/operations/logical.md#membership).** The item and the array element must be comparable by `==`. A literal list of integers or Booleans gives a disjunction of ordinary equality tests. For a finite union of string literals, the tests use the positions of the matching alternatives so the other branch keeps the remaining alternatives.

For a plain string, `role is in ["admin", "owner"]` gives a position with an extra alternative for every other string. The condition places the position below that last alternative. A later read sees the literal union when the facts exclude that alternative and the local still names the tested value. This follows the ordinary rules for a saved condition, `not`, a join and a write. A variable array gives no set of literals.

**Search.** Both arrays and strings use `length == 0` for `isEmpty()`, so a branch that rules out emptiness can read the first item. The methods `array.includes(item)` and `array.indexOf(item)` evaluate the receiver before the item. An implicit enumeration member or key set takes the element type as context. The [same loop](../packages/lowering/src/ranges.rs) as `is in` compares each element by ordinary equality, including nested values and NaN. The first match gives `true` or its index. Exhausting the array gives `false` or `none`.

String search methods take a single string argument. `includes`, `startsWith` and `endsWith` give a Boolean. `indexOf` and `lastIndexOf` give an optional integer in the target representation. The [IR operations](intermediate-representation.md#25-values) search UTF-16 code units, including lone surrogates. The lowering saves the receiver before a search expression that may write it.

**[Array iteration](../documentation/control-flow/loops.md#loop-variables-and-ownership).** A `for` reads its array once and uses the counter of [section 5.10](#510-for-over-a-range) from zero to the length, exclusive. An optional second name binds the immutable counter. The body can index the source with that name even when its length is unknown. A call or literal goes into an unnamed local. A place keeps its root, fields and indices, with computed and mutable indices saved before the loop.

The first name binds the indexed place. The [ownership pass](lowering.md#5-ownership) can later give that name the item at the last use of a local array. Writes require a mutable source with no readonly field along the path. Writing an item through its index invalidates any facts about a binding that may name that item. Each loop protects the collection and its ancestors against replacement, including through an outer loop binding. It also refuses a `reuse` of the reference that the collection is read through, because each round reads it again. Distinct fields and distinct constant indices are disjoint. Potentially equal indices overlap. A write through an [alias or a call](#effects) follows the same comparison.

**Checking an index (18b3, 2026-12-21).** The original integer must be at least the negated length and strictly below the length. An empty array has no valid item. [Bounds](../packages/checker/src/indices.rs) compares only the endpoints the facts leave uncertain. A known miss gives `CL060`, an uncertain miss needs `try` or `catch` (`E-ERR-3`). [The error](../conformance/level-1/arrays/checked-indices.fa) retains the original index, including its sign, and the length. `get` returns the item or `none` for the same bounds, including a known miss.

**[Slices](../documentation/values/ranges.md#slicing-with-a-range).** A slice reads the source, then the start and end in order, before checking either bound. It keeps any value that another operand could change. A missing start means zero. A missing end means the length, even when a stored range still has `includesEnd` set. A written range keeps the endpoint facts. A stored range needs a handler or `try` because its fields can change.

The two endpoints use the index checks below. A start or exclusive end may also equal the length. An inclusive end must fit as an item index before adding one. When the normalized end precedes the start, the slice uses the start for both bounds. A string counts UTF-16 code units. An array slice is a copy, including all nested items. A slice cannot be the target of an assignment.

**Counting from the end.** On a successful read or write, a negative index becomes `length + index`. A mixed interval needs a sign test. The opposite signs make overflow impossible. The checker holds an expression used by more than one test. For [nested assignments](../conformance/level-1/arrays/checked-writes.fa) each length and index is fixed on the way down, before evaluating the right operand or changing the destination.

**[Inline arrays](../documentation/collections/inline-arrays.md).** An inline array type includes its fixed capacity. A literal takes that capacity from its destination. Changing the capacity, or converting to or from a resizable array, requires constructing a new value. The capacity is a closed integer expression checked in the target range, then restricted to 0 through 4,294,967,295. An invalid bound gives `CL061`. Generic capacity parameters enter with level 2. A plain inline array has a length between zero and the declared capacity. Its `capacity` read evaluates the receiver even when only the constant is needed.

An oversized literal or a push to a certainly full array gives `CL062`. A successful push establishes that the old length was below capacity. If the checker cannot prove room, it holds the [constructed item](../conformance/level-1/inline-arrays/construct-before-push.fa) before comparing the length with the capacity. The failure path throws `CapacityError.InlineFull` before changing the initialized prefix. `reserve` and `insert` are unavailable. All other item operations use the initialized prefix.

**[Array sums](../conformance/level-1/array-methods/sum.fa).** `sum()` reads the array once. It uses the [same loop](../packages/checker/src/array_methods.rs) as an array of converted records, with a private total instead of an output array. Zero and each addition have the item's base type. Each step therefore honors the build's overflow policy and the rounding of a `Float32`, even if the caller accepts a wider result. A typed empty array returns its zero. A bare `[].sum()` needs a declared array type (`CL001`). A union of integer ranges uses the base of its numeric hull. When that hull includes negative numbers and values beyond `Int128`, no fixed base covers it (`E-NUM-15`).

**[Array order](../conformance/level-1/array-methods/order.fa).** `reverse()` and `sort()` hold a [private copy](../packages/lowering/tests/programs/array_reordering.ir) of the receiver and apply the corresponding in-place method to that local. The copy keeps the receiver's length fact and inline capacity. `reverseInPlace()` and `sortInPlace()` require a mutable place, obey the same [write restrictions](../conformance/level-1/array-methods/order-refusals.fa) as structural changes and preserve the length. Reversal works for every item type. Natural sorting accepts numbers or strings, including integer ranges and literal strings. [Custom comparators](../conformance/level-2/sort-callbacks.fa) are checked as function values.

The [language](../documentation/collections/arrays.md#common-methods) requires a stable sort. Integers compare exactly across the two storage kinds. Strings follow UTF-16 code unit order. Signed zeros are equivalent. The language leaves the position of NaN unspecified. The two engines place all NaNs last and keep their input order, so the remaining items are ordered regardless of where a NaN appeared.

**[Structural changes](../packages/checker/src/array_methods.rs).** A mutating method takes a writable place. The checker holds its indices before the arguments, including each successful bounds check. The operation finds its item in the array as the arguments leave it. An insertion accepts the end position. Other indexed methods require an existing item. A [direct argument](../conformance/level-1/arrays/argument-inside-receiver.fa) inside the receiver gives `EF030`. Copy the item into a local first. An argument can change the contents of the receiving collection, but one that replaces it or an ancestor gives `EFF001`. The same path comparison protects each indexed write during evaluation of its value. Disjoint fields and distinct constant indices can still change.

`push` takes [several items and spreads](../packages/checker/src/additions.rs), and so does the `add` of a pool. The arguments run in order, then each item is pushed and each collection appended without a list in between. An argument that changes a collection still to be spread is `REF013`, and a spread of the receiver is `EF030`. `...copy items` is a collection of its own. The checks of an inline array cover the whole call: the sum of the lengths must fit before the first item goes in. Native reserves the room of an ordinary array once.

On success, `push` adds the number of its items to the length, `insert` adds one, `delete` and `take` subtract one, and `clear` resets it to zero. A `pop` of a possibly empty array returns an optional and keeps zero as a possible length. A failing check leaves the array untouched. The active engines read `capacity` as `length`, but a capacity gives no proof of an initialized item. On arrays and strings, `reserve` checks and evaluates a nonnegative argument once and preserves the length.

**[Construction](../packages/checker/src/construction.rs).** `Array.from` and `GrowingArray.from` take a copy of the active items of an array, including an inline or growing array, into the requested storage. An explicit item type in `Array<T>.from` checks the items like a typed store. `Wants::ArraySource` carries it through branches and blocks to list literals while letting an existing inline array keep its capacity until the copy. A list literal also accepts its item type from the destination. With no explicit type or capacity the wrapper around such a contextual literal earns `WCL001`. `String.from` copies a string. Both constructors bind the source before evaluating the optional named `capacity`. This preserves the source's length facts and value even when computing the nonnegative hint modifies the original. The hint has no effect on length and its errors propagate normally.

**[Growing arrays](../conformance/level-1/growing-arrays/).** A growing array supports indexed writes and append. Removing, shifting or reordering existing items in place gives `CL040`. `sort` and `reverse` give an ordinary array, since a new order moves items. The engines use ordinary array operations on initialized items. A reference to an item [survives an append](#effects).

**[Byte sequences](../documentation/values/bytes.md).** `Byte` is an alias of `UInt8`. `Bytes` is fixed in length. It shares bounds, writable indices, iteration and slices with arrays, and keeps its own kind in a [union](../conformance/level-1/bytes/union.fa). `Bytes.from`, `Bytes.filled` and `toArray` produce independent values. The empty list can supply the items of `Bytes.from([])`. A list never becomes bytes by an implicit store.

**[UTF-8](../conformance/level-1/bytes/utf8.fa).** `toUtf8` replaces each unpaired surrogate. `String.fromUtf8` checks the result of decoding and throws `Utf8Error` at the first invalid byte position. `String.fromUtf8Lossy` substitutes replacement characters. Both preserve an initial byte order mark.

**Empty arrays. Decided by Fable on 2026-12-20.** Without context, `[]` has type `Array<Never>`. Every item type accepts `Never`, so the usual join gives `[[1, 2], []]` the type `Array<Array<Integer>>` and `if flag { [1] } else { [] }` the type `Array<Integer>`. Equality works in either order. An argument, a written result and a typed field default supply their expected type as before.

**Decided while building it.** Like `none`, an array whose item type remains unknown cannot give a type to a name, an inferred field or a tuple item. This gives `CL001` even inside another array. An inferred function result also needs a concrete item type, although a function can infer `None`. Until reference checking, replacing an array during evaluation of an item assignment so that its length has another identity gives `E-LEVEL-1`. The proof at the target no longer covers the store.

**Lengths on paths.** A guard on `box.items.length` can prove an access to `box.items[0]`. For a [narrowed collection](../conformance/level-1/field-facts/optional-lengths.fa), the presence of the alternative and its length occupy separate places. A push updates the length while preserving presence. Replacing the collection invalidates both observations. A direct array item read gets the range of its type. Bind it to a local to retain a proof across several reads.

**Legacy diagnostics.** The array case `ar-3` and the number cases `T-NUM-82-a` and `T-NUM-82-b` describe the same error. All use the array code `CL060` in place of the older `E-NUM-17`.

### 5.25 Errors

The documentation is [errors](../documentation/values/errors.md) (“Declaring error types”, “Throwing errors”, “Propagating errors with `try`”, “Handling errors with `catch`”).

**Decided by Fable on 2026-12-20.**

1. **An `Errors` type is a named union whose members are errors.** `type ApiError = Errors { AuthenticationError, TimeoutError = { duration: Integer } }` takes the whole path of [`Union { … }`](#523-named-unions): declaration, members as types, construction, patterns, equality, printing, lowering. One mark on each stored member, `Tagged::is_error`, says that it is an error, and `Types::is_error` that a type holds errors only.
2. **The errors of a function are one type**: the union of the error members it can fail with, or `Never`. `throws ApiError | StorageError.NotFound` is a written type, built by the function that builds every union, so `throws E.Bad | E.Other` and `throws E` are the same type when `E` has these two members. A type that is not errors only gets `EF020`.
3. **`throw value`** takes a value whose type holds only errors (`E-ERR-1` otherwise), a member or a union of members. It ends its path as `return` does and has the type `Never` where an expression is expected, by the rule of [section 5.13](#513-never). An uncovered error must be declared (`E-ERR-2`, at the `throw`).
4. **A call of a function that can fail must be covered** (`E-ERR-3`, with the documented message). `try` covers the whole expression on its right, nested calls included, and an assignment it prefixes. The errors that a `try` covered leave the body, and each must be declared (`E-ERR-4`, at the `try`).
5. **A `try` on an expression that cannot fail is the warning `W-ERR-1`.** `try` gives the value of its operand and changes nothing else.
6. **A defined function declares exactly the errors that leave its body**, down to each member. The errors that leave are gathered in `Body::errors` while the body is checked, the same set whatever the pass of a loop, and compared once at the end (`Checker::exact_errors`): a declared member that never leaves is `E-ERR-10` at the `throws`, which names it.
7. **A function whose body is a single expression infers its errors**, where it infers its result type and by the same mechanism ([section 3](#3-structure)). When it writes `throws`, rule 6 applies. A function whose body is a block declares them: without `throws` it cannot fail.
8. **The top level may fail**: what leaves it becomes the errors of the entry, never declared. The engines print `error: ` and the error, with the status 1.
9. **[The lowering](lowering.md#3-expressions)**: the errors of a body become the error type of its IR function, `throw value` the statement `throw`, and `try` leaves no trace.

**Handling errors (15b2). Decided by Fable on 2026-12-20.**

1. **One form.** In `left catch error => handler`, any expression can stand on the left, including a `do` block. The handler is an expression or a block.
2. **One destination for each failure.** `Checker::fails` consults `Body::cover` for both a call and a `throw`. A `Cover::Try` gathers errors to propagate. A `Cover::Catch` gathers errors for the handler and the facts at each failure. Without either, a `throw` leaves the body and a failing call gets `E-ERR-3`. Each cover lasts only for its operand, so the handler sees the enclosing cover.
3. **A `try` inside the left operand gets `E-ERR-6`** because the handler would catch what the `try` means to propagate. The parser reports `try load() catch error => 0` directly. The checker catches nested uses too, including a `try` in a `do` block. The failed body gets no further comparison with its `throws`.
4. **The handler receives an immutable local** whose type is the union of the failures. It lives only in the handler, may go unread without warning and can be printed, tested or thrown like any other error.
5. **The handler is a branch.** The expected type reaches both branches. The same join as for an `if` gives the type and interval of the result. A statement discards both results. A branch ending in `return`, `throw`, `break` or `continue` contributes no value. The function and loops around the handler still receive its jumps.
6. **[Facts at failure](../packages/checker/tests/cases/errors/the-handler-joins-facts-at-failures-and-both-ends-meet.fa).** The handler starts with the join of the facts at each failing call or explicit throw, after evaluating its arguments or error and before learning any guarantees of success. After the `catch`, the ends of the successful path and the handler join. A local of the left block is out of scope on both exits. Loop rehearsals do the same work silently.
7. **A [partial handler](../conformance/level-1/errors/the-documented-score-handlers.fa)** uses ordinary narrowing. After a match on `ApiError.TimeoutError`, `else => throw error` throws exactly the remaining alternatives. A missing case without `else` gets `E-WHEN-1`. Declaring an error handled on every path gets `E-ERR-10`.
8. **A left operand that cannot fail gives `W-ERR-2`.** The checker checks the handler as unreachable and omits it from the checked program.
9. **[Lowering](lowering.md#3-expressions)** writes the two blocks as the IR statement `do … catch`, with one destination for a value.

**Built-in errors (15b3, 2026-12-21).**

- `Error` includes the [built-in errors](../documentation/values/errors.md#the-error-type) and the errors declared in the checked files. The [level 2 rules](#73-methods-alternatives-and-literals) also cover local declarations and generic applications. Each prelude member has its own identity, even when a [declaration hides its name](../conformance/level-2/generics/error-shadowing.fa). `CapacityError.InlineFull` is qualified. Other prelude members use a [root tag](intermediate-representation.md#tagged-types).
- The regular coverage and narrowing rules handle `is Error`, `when` and a [partial handler](../conformance/level-1/errors/built-in-partial-handler.fa). A test `is Error` that must succeed warns with `W-ERR-4`. Its impossible negation gets `E-CMP-7`. Reading data before narrowing gets `E-NAR-1`.
- `toString()` on a value uses a template with a single expression. This preserves the tag and data of an error, including when a handler prints it before rethrowing it. The same operation works on the other printable types.

**The checked program.** `Body::errors` holds the errors that leave a function or the top level, `Never` when it cannot fail. `ExpressionKind::Throw` holds the error and has type `Never`. Its path ends as for a call of type `Never`. `ExpressionKind::Catch` holds the two blocks and the identifier of the local that receives the error.

**Decided while building it.**

- **The error is a parameter of the handler block.** This gives it an unknown position in its union on entry, just like a function parameter. The checker marks it read. For an unreachable handler it has no type, so uses of a missing error do not cause further diagnostics. Checking this handler on a copy of the body keeps its locals, jumps and failures out of the result.
- **Each active `catch` keeps one set of facts** behind a box. Each failure copies the current facts once and `gather` joins them as for `break`. The two ends join by moving their facts. Code left out after an unconditional exit restores the enclosing cover as well as the body's errors.
- **The messages name the errors exactly.** `` `saveScore` does not declare `ApiError.TimeoutError` `` names the member thrown, where the documentation writes `ApiError` for a member of a type of three: the rule is exact down to each member, so the message says which one. Codes come from the legacy cases: `E-ERR-2` for `throw` and `E-ERR-4` for `try`.
- **A call met while the errors of its callee are still inferred reads none**, and the callee gets `EFF020` at the end only when its errors are not none. A recursive function of one expression that cannot fail, like `countdown`, keeps compiling with its written result. On a refused cycle, a `try` on such a call also warns `W-ERR-1`, since it read none.
- **A failure never reached leaves nothing**, as a `return` never reached decides no result: `return 1` then `throw E.Bad` declares `E.Bad` for nothing (`E-ERR-10`).
- **One problem, one diagnostic.** A call that nothing covers, or whose callee's errors could not be inferred, has no value; a `throw` or a `try` of an undeclared error makes its statement fail. The body then has an error and its `throws` is not compared.
- **`try` before an assignment is a statement.** A [fallible target or compound operation](../conformance/level-1/errors/try-on-an-assignment.fa) justifies the prefix. If only the assigned value can fail, write `total = try read()`. The checker checks the operation under a fresh cover when the target is safe, so a failure in the right operand alone cannot justify the prefix (`E-DECL-15`). `try let` is “a statement used as a value”, which the documentation does not show. `try` adds no level of depth: it leaves no trace in the checked program.
- **A default that calls a function of one expression with a written result** now needs its body for its errors, so a type whose default reaches that type again through such a body is a recursive type (`E-LEVEL-1`), as [section 5.18](#518-types-and-objects) decided for cycles of defaults.
- **Clauses and predicates.** The condition language already refuses `try`, `catch` and `throw` (`E-CONTRACT-2`) and calls only predicates, so nothing in a clause can fail; the parser refuses `throws` on a predicate (“A predicate cannot declare effects”).

**Errors as values.** An [error member](../documentation/values/errors.md#the-error-type) can be stored, passed as an argument and included in a value union. The [return rule](../conformance/level-1/errors/errors-belong-in-throws.fa) excludes errors from the direct alternatives of a successful result. `Checker::success_type` checks both written and inferred types, including aliases and optionals. A returned record can still describe a previous failure in one of its fields. Only a failure path contributes to the errors a function must declare.

### 5.26 Built-in members

**Parsing numbers.** The [fallible conversion](../documentation/types/type-conversion.md#fallible-conversions) `Integer.parse(text)` takes one string and can throw `ParseError`, including for a literal argument. The same rule applies to the signed and unsigned fixed integer types, `BigInt`, `Float`, `Float64` and `Float32`. The receiver gives the result type. A method call that can fail needs `try` or `catch` as usual.

[`Checker::parse_text`](../packages/checker/src/parsing.rs) holds the argument once. An input that never completes leaves before the parse and its failure path. The [IR operations](intermediate-representation.md#25-values) produce optionals. On `none` the checker supplies a throw with the [original input and a message](../conformance/level-1/parsing/errors.fa). An [integer](../conformance/level-1/parsing/integers.fa) first parses exactly as a `BigInt`. A bounded result must pass the two inclusive comparisons before `to_integer`. Out-of-range text follows a second `ParseError` path. The target's `Integer` limits apply in every build mode. [Floating-point parsing](../conformance/level-1/parsing/floats.fa) produces a binary64 value and uses the ordinary float conversion for a `Float32` result.

The documentation is [numbers](../documentation/values/numbers.md#constants) and [math functions](../documentation/operations/arithmetic.md#math-functions). The IR gives the [functions of one float](intermediate-representation.md#25-values).

**Decided by Fable on 2026-12-20.**

1. **Members of built-in types** are available with their type. Level 2 adds [method references](../conformance/level-2/builtin-functions.fa) and methods on user types.
2. **Member lookup** in `members.rs` uses the receiver type, name and form. Methods that need places, checked arguments or bounds dispatch from `Checker::method_call`. Other members use `member_of`. Three forms reach it: a property read without parentheses (`items.length`, from the read of a field), a method called with its arguments (`ratio.isNaN()`, from a call whose callee is `receiver.name`), and a constant read from the name of a type (`Float.infinity`, from a path whose first name is a number type of the prelude that no local hides). `items.length` moved there: the read of a field no longer tests the name `length`.
3. **The members.**

| Receiver | Members | Result |
| --- | --- | --- |
| A value of a float type | `floor()`, `ceil()`, `truncate()`, `round()`, `sqrt()`, `abs()` | The receiver's float type: `ExpressionKind::FloatFunction` |
| A value of a float type | `isNaN()`, `isFinite()` | `Boolean` |
| An integer, a big integer or a percentage | `abs()` | The magnitude in the original numeric kind |
| An integer or float | `clamp(min, max)` | The receiver’s numeric type |
| `Math` | `min(a, b)`, `max(a, b)` | The common numeric kind, with the selected bounds for integers |
| A fixed integer type | `round`, `floor`, `ceil`, `truncate` | An integer after a checked conversion |
| An array or string | `length` | `Integer`, the length in the facts ([section 5.24](#524-arrays)) |
| An array or string | `capacity`, `reserve(n)` | A nonnegative integer, or `Void` |
| `Array`, `Array<T>`, `String` | `from(source)`, `from(source, capacity = n)` | A new array or string |
| An array or string | `isEmpty()`, `includes(item)` | `Boolean` |
| An array or string | `indexOf(item)` | `Integer?` |
| A string | `startsWith(search)`, `endsWith(search)` | `Boolean` |
| A string | `lastIndexOf(search)` | `Integer?` |
| An array or string | `get(i)` | Optional item or optional string |
| A string | `codeUnitAt(i)` | Integer from 0 to 65535 |
| An array | `reverse()`, `sort()` | A copy of the same type |
| A mutable array | `reverseInPlace()`, `sortInPlace()` | `Void` |
| An array of numbers | `sum()` | The item's base type |
| An array | `push` of any number of items, `insert`, `delete`, `take`, `pop`, `clear` | `take` returns the item and `pop` an optional, the others return `Void` |
| `Float`, `Float64`, `Float32` | `maxValue`, `infinity`, `nan`, `epsilon` (2^-52, and 2^-23 for `Float32`) | A float constant of that type |
| A fixed integer type | `minValue`, `maxValue` and `Integer.jsMaxSafeInteger` on `Integer` | An integer with its exact interval |

4. **A receiver is any expression**, evaluated once: a local, a parameter, a literal (`2.5.round()`, `-2.5.round()`, which the parser reads as `(-2.5).round()`), a parenthesized expression (`(left / right).isNaN()`), a call. It must be present by the facts, as for `.`.
5. **A constant is the literal it stands for.** The checked program holds `ExpressionKind::Float` or `ExpressionKind::Integer`, so `Int8.maxValue + 1` is the certain overflow `E-NUM-10`, `let big: Integer = Int32.maxValue + 1` is accepted, and a finite float constant adapts beside a `Float32` as a literal does. An infinity or NaN keeps its type: `single < Float.infinity` is `E-NUM-11` (write `Float32.infinity`).
6. **Diagnostics.** An unknown built-in member gives `E-OBJ-5`. Calling a constant or property gives `FN064`. Missing or extra arguments give `FN024` or `FN025`. A method used without parentheses needs a function value.

**Decided while building it.** The receiver of a method is checked before its arguments, and an object, an enumeration or a tagged receiver is refused after it is checked. A `Float32` constant printed by the console or a template goes into a local of its type in the [lowering](lowering.md#3-expressions), since its type chooses its printed form.

**Extrema.** The checker [selects the result interval](../packages/checker/src/math.rs) by applying the same minimum or maximum to the two lower bounds and to the two upper bounds. A clamp selects the larger of the receiver and lower bound, then the smaller of that result and the upper bound. A potentially negative integer magnitude uses the ordinary negation verdict, including the minimum signed integer.

#### Integer bit methods

The [six bit methods](../packages/checker/src/bits.rs) return the full integer type of the receiver. The argument to `bitAnd`, `bitOr` or `bitXor` must fit that type. `bitNot` has no argument. A shift takes an `Integer` amount. The width of `Integer` is 64 on both targets.

The facts decide `0 <= amount < width`. A proof removes the check and a disproof gives `E-NUM-20`. Otherwise the checker captures the amount once and inserts an ordinary comparison and a throw of `ArithmeticError` on the failing path. The usual rules for `try` and `catch` apply.

### 5.27 Fields

The [Fields rules](../documentation/types/fields.md) give each leaf one bit, starting at zero. The checker interns the ordered list of dotted leaf paths. Every declared group has a leaf, so this list identifies the groups as well as their order. A second declaration with the same list has the same type.

- A qualified path, a typed literal and a key set in a Fields context give the same checked constant, a mask of up to 128 bits. Naming a group includes all its leaves. Explicit braces select just the listed children, including none for an empty group in a value.
- A key set can read its type from the other operand of an operation. The checked operands stay in written order. `+`, `-` and their compound assignments combine or remove flags of the same type. The right operand of `is in` selects the membership rule. For a Fields type every bit on the left must also be on the right.
- `is` and `when` compare masks for equality. A successful literal match proves an optional set present. A failed match can leave another set. Coverage counts distinct masks against the number of possible sets without enumerating them.
- Integer conversion requires room for every mask of the declared width. `toStringArray()` returns the selected paths in declaration order.

See the [source programs](../conformance/level-1/fields) and their [lowering](lowering.md#3-expressions).

### 5.28 Named arguments and parameter defaults

Level 1 supports the [parameter rules](../documentation/functions/defining-functions.md#parameters) for direct calls to declared functions. The declaration supplies the names and defaults. A later function type carries neither.

The checker checks each default once, before introducing its parameter or assuming any precondition. The only parameter names in scope are those declared earlier. The default becomes an internal function of those parameters, appended after the source functions. Reads in a default count as uses. Errors from a default contribute to the declared or inferred signature, including when a particular call overrides that default. Predicate defaults must satisfy the same restrictions as the predicate body.

The caller binds arguments in three steps.

1. Match positional arguments to the first parameters and each named argument to its parameter. Check and save the supplied expressions exactly once in written order. A [local function](../conformance/level-3/references/local-binding.fa) and a common method of several alternatives bind through the same code. They only answer what the function does with each argument.
2. Walk parameters in declaration order. The caller supplies each omission like the same argument written in the call, so a function never has to choose between two places. A failure leaves the binding immediately. The next default and the body cannot run.
   - A default that only names a parameter, a part of its pattern, a module value or a field of one has no function: the caller [lends this place](../conformance/level-3/references/default-places.foreign.fa). A local function also lends [the places and callbacks around it](../conformance/level-3/references/structure-defaults.fa).
   - A constant (a number, a text, a Boolean, `none`) has no function either. The caller gives it to the call itself, written or not, so that a block kept after the call [can follow it](../conformance/level-6/functions/constant-arguments.fa).
   - Any other default is a function of the earlier saved values, and binds the names of their patterns again. In a local function, one that reads what is around it is a closure beside the function. A body that captures the function captures the closure with it.
   - A default that must [wait for one that runs in the function](../conformance/level-3/references/default-order.fa) runs there too: after a pattern, when the default of a field reads something, or when it calls its own function. It can only give an [ordinary value](../packages/checker/tests/cases/effects/structure-defaults.fa).
3. Prove the preconditions on the bound values, call the function with the saved arguments in parameter order and learn the guarantees. A default contributes its interval and any proven offset from an earlier parameter. Temporaries created by a predicate call in a clause are separate from the parameters of the declaration.

The [conformance cases](../conformance/level-1/calls) cover [missing arguments](../conformance/level-1/calls/errors.fa), [explicit overrides and order](../conformance/level-1/calls/order.fa), [a failing default](../conformance/level-1/calls/failures.fa) and [contracts](../conformance/level-1/calls/contracts.fa).

## 6. Facts and contracts

The documentation gives the rules: [range analysis](../documentation/values/numbers.md#range-analysis), [narrowing](../documentation/control-flow/conditionals.md#narrowing) and [what the compiler proves](../documentation/functions/contracts.md#what-the-compiler-proves) for a contract. The [contracts design](contracts.md) shows how a branch, a call and a return share one flow of facts. This section records the representation chosen on 2026-12-20.

### 6.1 One form of fact

A **value** is an integer, a Boolean, an array or string length or the position of a union alternative at one moment. It never changes. A **place** names a value plus a constant, and a write makes it name another one. A fact is a **bound** between two values of the form `a − b <= k`, where `a` and `b` are each a value or zero, and `k` is a constant.

| The source says | The facts hold |
| --- | --- |
| `x <= 9` | `x − 0 <= 9` |
| `x >= 0` | `0 − x <= 0` |
| `i < n` | `i − n <= −1` |
| `i < items.length` | `i − items <= −1` where `items` names its length |
| `let j = i + 1`, computed exactly | Nothing new: `j` names the value of `i`, plus 1 |
| `ready`, a `Boolean` | `0 − ready <= −1`: a Boolean is 0 or 1 |
| The type `Int8` | `x − 0 <= 127` and `0 − x <= 128` |

- **The interval of a value is its two bounds against zero.** The range of a type, the narrowing by a comparison and a relation between two values are one mechanism.
- **The negation of a bound is a bound**: `not (a − b <= k)` is `b − a <= −k − 1`. The two branches of a test learn the same kind of fact.
- **Bounds add up along a chain**: `i − n <= −1` and `n − 0 <= 10` give `i − 0 <= 9`. The tightest bound of each pair is the answer. A chain that gives `a − a < 0` says that the code is never reached.
- **A copy and an exact offset cost nothing.** After `let j = i + 1`, every fact about `i` is a fact about `j`, and `i += 1` makes `i` name its old value plus 1. Only a test, a clause, a meeting of two paths and the start of a loop state a bound.
- **A write forgets nothing.** The place names a new value. What was known of the old one stays true, for the places that still name it and for the chains through it: after `let j = i + 1`, a write of `i` leaves `j` with everything it knew.

A union contributes the position of its alternative ([section 5.20](#520-unions)). Bounds and remembered tests carry it through declarations, joins, loops and early exits.

A test already uses the bounds alone. A **remembered test** is a Boolean value and the condition that it is 1 exactly when holds ([section 5.9](#59-a-test-that-the-facts-remember)). Both speak of values, so this never becomes false and no write invalidates it. What the path knows of the test is the interval of that value, like any other: fixed at 1 where the test is known true, at 0 where it is known false, open after a join of the two. A `let` that saves a test, a test that an `or` leaves as a join and a Boolean argument are this one thing.

### 6.2 Four operations

`facts.rs` holds the facts at one point of a body. Every rule that reads or changes a fact goes through four operations, which mean the same for a condition written in the code and for a clause of a signature.

| Operation | Meaning | Who uses it |
| --- | --- | --- |
| **Learn** | Add a bound, and tighten the intervals along the chains it completes. A bound that the facts already prove states nothing, and one that they refute leaves the code never reached. A bound that newly fixes the value of a remembered test goes on with the outcome of its condition. | A branch of `if` or `while`, the code after `assert`, the start of a loop, the `where` clauses at the start of a body, the `ensures` clauses after a call. |
| **Prove** | Answer whether a bound always holds, never holds, or is unknown. Nothing changes. | The overflow of an operation, a value where a type is expected, a condition already decided, a `where` clause at a call, an `ensures` clause at a `return`. |
| **Write** | A place names the value written: the same value plus a constant for a copy or an exact offset, a new value with the interval of the expression otherwise. Nothing is removed. | A declaration, an assignment. Later, a call that `mutates`: a new value known by its type. |
| **Join** | Two paths meet: a bound that one path states is kept when the other proves it, at the larger of their two tightest bounds ([section 6.9](#69-storage-and-cost)). The tests remembered before the paths split are kept. A path never reached does not count. | The end of an `if`, the start of a loop, the code after a `break`. |

A question that the facts leave unknown has the answer its rule gives, and the facts do not choose it: a compile error for a `where` or an `ensures`, a check at run time for an overflow, and the `IndexError` path for an index.

### 6.3 What an expression gives

| Expression | Besides its type |
| --- | --- |
| An array or string | Its length interval and, for a tracked path, the value that names the length. |
| An integer | Its interval, as since level 0. When it is a place plus a constant computed exactly (`i`, `i + 1`), the value that the place names and the constant too. |
| A Boolean | Its **condition**: the bounds of a comparison, `not`, `and`, `or` of conditions, or else the bound “it is 1” on its own value, which decides a literal and says nothing of a call or of a comparison of strings or floats. |

A comparison is one or two bounds: `a == b` is `a − b <= 0 and b − a <= 0`, and `a != b` is its negation. A side that is not a value plus a constant counts by its interval. A Boolean compared with one that is a constant, `true` or `false`, is the condition of the other side or its negation: `positive(a) == false` says what `not positive(a)` says, where the two sides alone would lose the test.

The facts of the two outcomes of a condition come from **one visit** of its tree. For `left and right`, the right side is read with the facts of `left` true, the outcome true is the one of the right side, and the outcome false joins the two ways to be false. `or` is the mirror, and `not` exchanges the outcomes. The same visit checks the code of the right side, so in `i < last and i + 1 < length` the left side proves the addition exact.

An outcome that is a join loses what each way knew: after `a > 0 or b > 0`, neither `a > 0` nor `b > 0` holds. That outcome remembers the condition as a test, with its value fixed, and an equal `and` or `or` read later is decided by it. This is what forwards a clause to a callee that asks the same.

An expression read from a place keeps the value it read. A later write changes what the place names and not that value: `x < { x = 5; 10 }` compares the old value with 10. This is the "value identity" of the proposal. It also keeps the interval it read, which stands alone when the facts no longer know the value: a value made in the right side of an `and` is unknown to the path that skips it, so it is gone where the two meet.

### 6.4 The flow in a body

The body being checked holds the facts at the point reached. Checking a statement changes them, in the order the program runs.

| Construct | Facts |
| --- | --- |
| A parameter, the result of a call | The range of its type. The result of a call of a function with guarantees is a new value, about which the call learns them. |
| `let`, `mutable`, an assignment | The place names the value of the expression: the same value plus a constant for a copy or an exact offset (`x += 1` included), a new value with the interval of the expression otherwise. |
| `if` | The condition gives two sets of facts. Each block starts with its own, and their ends are joined. |
| `return`, `break`, `continue`, a `loop` without `break`, a call of a function of type `Never` | The code after it is not reached, so the join after an early exit keeps the other path alone. |
| A condition with an outcome never reached | The warning `W-BOOL-1`. The block of that outcome is still checked, as code that is never reached: a condition in it warns no second time, and its end does not count where the paths join. |

### 6.5 Loops

The start of a loop joins the facts that enter it with those of the end of its body and of each `continue`. A place that a way back **rewrites** (it names another value, or another constant, than at the start) names at the start a new value, the same for every round. That value starts with what the entrance knows: its interval, and for each **candidate** pair, the tightest bound that the entrance gives between the place and another place. A pair is a candidate when a chain of stated bounds links its two places at the entrance or on a way back. A bound that is weaker on the way back is **dropped**: only the type and the chains of the bounds kept bound it, and it never returns for that loop. This repeats until nothing changes: no place newly rewritten, no new candidate, no bound dropped. The code after the loop joins the facts of every `break` and of the other exits in [section 5.3](#53-facts-in-loops).

A place that no way back rewrites keeps its value, and so everything known of it: a loop needs no rule for what it does not write. With `mutable i = 0` and `while i < n { i += 1 }` on `n: Integer where self >= 0`, `i` is rewritten, the way back links it to `n`, and the entrance gives `i − n <= 0` from its intervals: the way back keeps it, and the loop ends with `i == n`.

The checker rehearses an outermost loop in passes. Each pass starts with a copy of the body at the entrance and walks the loop once, inner loops included. Each loop starts without the bounds it has dropped so far. The checker joins the end of the body with the `continue` paths before comparing with the start. A bound weakens in that join exactly when it weakens on some way back.

A rehearsal reports nothing and records no calls. A function whose result a call needs to infer has its own walk, so its checked body and diagnostics survive the rehearsal. After the first rehearsal that drops nothing, the checker walks the loop once more on the original body, with diagnostics and calls.

Independent counters nested 100 deep can lose their upper bounds in one pass. A chain of copies can take several passes, one for each copy. So can nested loops when each way back depends on the next loop's condition being false. In both cases each pass visits each loop once.

A bound that grows is dropped, not replaced by the weaker bound that would hold. With `mutable last = 0`, a loop `while index < n { index += 1; last = index }` keeps `last − n <= 0`, which its entrance knows from `n >= 0`. Inside `while outer < n`, the entrance knows `n >= 1` and so `last − n <= −1`: the way back gives 0, and nothing is left between `last` and `n`. This is the rule of the documentation ("drop a bound as soon as it grows"); a test or an `assert` after the loop states what it lost.

The bounds dropped by a loop stay dropped for the whole walk of its outermost loop. The documentation does not say whether an inner loop starts again when an outer one drops a bound: this is the reading with a bounded cost, and its result is the same on every compiler that walks in source order.

### 6.6 Overflow

A result that can overflow is known **by its type only**. Development builds stop on overflow. Where the type supports wrapping, release builds wrap. A fact must hold in both modes, so the part of the range that survives a stop proves nothing. This replaces the rule of section 2.3 that kept that part. An offset is a fact (`j − i <= 1`) only when its operation has no check.

### 6.7 Contracts

A signature is the types of a function and two lists of conditions: its `where` clauses and its `ensures` clauses. They are the conditions of section 6.3, written over the parameters and `result`, so a clause needs no machinery of its own.

| Where | What happens |
| --- | --- |
| The signature | A body that holds the parameters reads each `where` like an `assert`: a clause is typed like any condition, and the next one is read knowing it. The signature keeps each condition, and that body. |
| The start of the body | A copy of the body of the signature: the parameters are the same values, and the clauses are already learned. |
| The signature, after its `where` | A copy of that body, where `result` is declared after the parameters, reads each `ensures` the same way. The signature keeps each condition. |
| Each `return`, the final expression, the end of a function without result value when it is reached | Prove each `ensures`, with `result` standing for the value returned. A returned `if` is proved branch by branch, each with its own facts. |
| A call, once its arguments are bound | Prove each `where`, with the side of each argument in place of the value of its parameter: the false outcome of the condition is never reached. One that is not proved is an error at the call. |
| After the call | Learn each `ensures` about the arguments and the value of the call, which is a new value of the caller. |
| A `predicate` | A function of result `Boolean` whose signature also holds the condition of its body. A call of it is an ordinary call that gives this condition, with the arguments in place of the parameters, where a call of a function gives a Boolean that says nothing. In a clause, it gives the condition and no call. |

A clause is never run, so reading it makes no value: the values of a signature are its parameters with intervals (including array and string lengths and union positions), in their order, then `result` when it has a range in the facts. A call gives the sides of its arguments and the value of the call in that order, and a return gives the parameters themselves and the value returned. Its offsets are numbers, not operations: `where i + 1 < length` writes the bound `i − length <= −2` and no addition. The body of a `predicate` is code, so each of its operations must be proved exact. The value of `result` is drawn right after those of the parameters, before the clauses are read: a clause with an `or` remembers a test, which is a value too, and must not take that number.

`call_clauses` takes the side of each argument by the declared parameter type, so an integer given to a union contributes its position and the next argument still reaches its own parameter. Only a Boolean argument in a clause or predicate skips saving its test ([section 5.9](#59-a-test-that-the-facts-remember)). A return uses the same `Value::saved` with the written result type.

A clause can name a predicate declared anywhere in the file: the signatures of the predicates are read before the others, and the body of one is checked at the first call that needs its condition. A predicate is a condition written once and copied at each call, so it has a size: a call counts in the nesting of its caller one level for each part of the condition, and the limit of the nesting is also the limit of what a call can copy.

For a conjunction, [the diagnostic at the call](../packages/checker/tests/program.rs) can name a missing bound in the caller's terms. It uses the same parameter ordering and exact offsets as the proof. It never presents an arm of a disjunction as a requirement. An [offset on a length](../conformance/level-1/contracts/a-predicate-proves-an-index-past-an-offset.fa) and a [type bound](../conformance/level-1/contracts/a-type-bound-proves-an-exact-increment.fa) use the ordinary rules for an exact comparison.

### 6.8 What the later stages receive

Nothing new. A clause leaves no trace in the checked program, and a predicate is a function like another. The facts only decide what the checked program already says: whether an operation has a check (`Overflow`), and whether an index or divisor is proven safe. The [intermediate representation](intermediate-representation.md) gains no instruction for a contract.

### 6.9 Storage and cost

**The measure.** The first storage kept the set of bounds closed: every chain was stored as its last bound was learned. A body of 1,000 values that are each another one plus a constant, each tested against a limit, took 40 seconds to check, and the set grows with the square of the values related. The storage below replaces it. It is the one of the proposal: "store sparse edges per body, query requested pairs on demand".

**What the facts hold**, for the path being checked:

| Part | Content |
| --- | --- |
| A place | The value it names, a constant, and the range of its type. |
| A value | Its interval, kept tight: learning a bound moves the ends of the intervals along the stated bounds until nothing moves. |
| The stated bounds | For a pair of values, the tightest bound stated between them, when it says more than their two intervals. |

A value has a number that no other value of the body takes, on any path, so that two paths that meet never confuse two values.

**Prove** searches. The tightest `a − b` is the smaller of what the two intervals give and of the shortest chain of stated bounds from `a` to `b`. The search visits first the value whose distance, plus the least that a chain adds from there to `b`, is the smallest. The two intervals give this least, so the first visit of a value has its shortest chain, and the search stops at `b`. It also leaves out what exceeds the bound to prove: most questions visit a few values. It ends because learning refuses the bound that would close a chain below zero. A copy and an offset state no bound.

**Join.** Two paths meet with three rules.

1. A place that names the same value and the same constant on both paths keeps them. Any other place names a **new value**, whose interval holds the two it replaces.
2. A bound between two values that both paths know is kept when both paths prove it. Stated the same on both, it stays as it is. Stated on one, or differently, it becomes the larger of the two tightest bounds, each found by a search.
3. A new value is first bound to the two values that its place named, where both paths know them. On its own path the place is that value, so the bound is the larger of zero and of what the other path gives. Then it is bound to the value of each other place of both paths, a new value included, when a chain of stated bounds links the two on one path at least and the joined facts do not prove that bound yet: by the larger of the two tightest bounds.

A chain through the old values gives most of what the place knew, so a join states few bounds. After `if value > best { best = value }`, the new `best` is at least its old value and at least `value`: two bounds, and the chain gives every value compared before. After `if ready { i += 1 }`, `i` is its old value or one more, and whatever bounded the old value bounds it.

A value that both paths know stays, even when no place names it any more: a chain can pass through it. A value that only one path knows goes away with its bounds. A relation that neither path states is not invented: after `if ready { a = 1; b = 1 } else { a = 2; b = 2 }`, `a` and `b` are each between 1 and 2 and nothing says that they are equal. The closed set of the documentation would know it, at the cost of every pair of values written in a branch.

**Cost.** A write costs nothing. An `if` copies the facts and joins them, which costs the values and the bounds of the body, plus a search for each bound that differs and for each place rewritten. Learning a bound moves the intervals along its chains. So a body whose statements all state a relation costs the square of its size, and no more: nothing is stored for a pair that the code does not state.

| Body, checked by a release build | Closed set | Stated bounds |
| --- | --- | --- |
| 1,000 values `x + k`, each tested against `n` | 39.8 s | 0.05 s |
| 10,000 of them | Beyond 60 s | 3.9 s, 90 MB |
| 10,000 literals, each tested against `n` | 1.6 s | 3.4 s, 83 MB |
| 999 `assert a < b` in a chain | 7.8 s, 82 MB | 0.06 s |
| 10,000 of them | | 6.8 s, 80 MB |
| One condition of 250 `a < b` joined by `and` | 0.7 s | 0.03 s |
| 600 times `if value > best { best = value }` | | 0.24 s |
| 300 compare-and-swaps in a row | | 0.15 s |

The compiler written in Fa takes 2 to 4 times as long on these bodies, which are nothing but questions to the facts.

The places, the intervals and the bounds are [tables in the order of their keys](../packages/checker/src/facts.rs), with the keys and the values in two lists: a search reads the keys alone. Two paths share a table until one of them changes it. A join and a bound that moves many intervals each write their changes in one walk of the table. A function of 1,000 statements takes a few hundredths of a second. A loop that shifts a chain of copies (`a = b`, `b = c`, and so on) takes one pass for each copy, and each pass compares every pair of its places: 100 copies take 0.2 s.

### 6.10 Slices

Each slice is one task and lands green. The relations between two places arrive after the intervals, behind the same four operations.

| Slice | Brings |
| --- | --- |
| Facts in branches | `facts.rs` on intervals, conditions, `if`, early exits, assignment, section 6.6. A loop forgets every `mutable` value at its start. |
| Facts in loops | Section 6.5. |
| `assert` | Learn its condition for the rest of the block. |
| Relations | Bounds between two places, exact offsets, their join and their drop in a loop. A dense reference on small bodies checks every answer. |
| Values | The storage of section 6.9: a place names a value plus a constant, the bounds are stored as stated and a question searches them. The same answers, at a cost that the body size bounds. |
| Syntax of contracts | `where`, `ensures` and `predicate` in the parser and the formatter. |
| Contracts | Section 6.7 for the functions of a file, on integers and Booleans. |
| Remembered tests | The end of section 6.1: a saved test narrows where it is tested, and an outcome that is a join keeps its condition as written. |

Conditions in a body can read [fields](#518-types-and-objects), [array lengths](#524-arrays), string lengths and table sizes. The [contract checker](contracts.md) publishes these observations for parameters and stable public paths. `is none` tests the position of a union alternative ([section 5.16](#516-narrowing-and-)). [Section 8](#contracts-over-changes) covers `mutates`, `old` and `new`.

## 7. Level 2

The [level 2 programs](../conformance/level-2) and the [projects with several files](../conformance/modules/level-2) exercise the same checker. The [driver](driver.md) supplies the file table, the parsed sources and the entry file. By the time the checker returns, every executable function has a concrete signature, every qualified reference has a destination and every entry has an initialization order.

### 7.1 Files and startup

[Lookup](../packages/checker/src/modules.rs) searches lexical scopes from the inside out, then the prelude. Each file binds the name of its own export. The [namespace prefixes](../documentation/architecture/modules.md#import-rules) `folder`, `root`, `library`, `deps` and `std` are reserved for paths. A binding with one of those names gets `MOD019`. A field such as `tree.root` is still valid.

The [codebase](../packages/codebase-parser/src/codebase.rs) selects the starting table for a file. Each member lookup stays in that table. A bare name matching a neighbor can produce a suggestion like `folder.format`. Only a resolved path can request a [neighbor, script or dependency](driver.md#project-compilation) from the driver. Adding a file cannot redirect a path to another namespace.

Every scope reserves its alias names before resolving the right sides. This lets a [forward alias](../conformance/level-2/modules/alias-before-prelude.fa) hide a prelude name. Only the alias being defined skips its own reservation. For example, `use User = folder.User` can [re-export a neighbor](../conformance/modules/level-2/reexport/index.fa). A [destructured alias](../conformance/level-2/modules/forward-aliases.fa) waits until the checker can resolve the whole pattern, including nested aliases. On the final pass the checker reports any missing members. A [standard namespace](../packages/checker/tests/cases/later-levels/standard-aliases.fa) of a later level keeps the same diagnostic through a direct access, an alias or a pattern. The checker reports unavailable declarations when it collects the members of a namespace or a module, even when the entry never reads them.

A module exports one declaration. The file name designates that export. [Paths](../packages/checker/src/modules/paths.rs) follow folders, namespace members and aliases until a type, function or value takes over the remaining selectors. A `use` alias resolves in the original scope of its right side and keeps the selected declaration's identity. This also applies to a [generic export](../conformance/modules/level-2/generic-exports). Access to a private name is checked where the path crosses the namespace or type boundary. Only the declaring file can change a [mutable namespace member](../conformance/modules/level-2/member-writes). Assignments, iteration bindings and collection methods check the same permission. A [standalone statement](../conformance/level-2/modules/writes.fa) or a test can update a visible mutable binding. A [write from a function](../packages/checker/tests/cases/modules/effect-on-write.fa) requires a level 3 effect.

[Initializers](../packages/checker/src/startup.rs) have two separate checks.

1. Check the declaration in its own scope, even when it has no readers. A read can require the type of another declaration before its turn. The active stack detects a cycle that prevents inference. A [pattern](../conformance/modules/level-2/pattern-values) has one source function and one projection per name. A pattern with no names still needs a valid source. An initializer handles any error before publishing its value.
2. Walk the checked bodies to find reads, following calls, generated defaults and closures. A dependency must be ready before its reader. Source order breaks ties among ready initializers. A cycle gives `MOD007` on the participating declarations, leaving a [dependent outside the cycle](../conformance/modules/level-2/unrelated-cycle) unmarked. Keep the reachable part of the order for each entry or test. Lowering exposes each value once and reads of that binding see subsequent writes.

In a standalone file an ordinary statement keeps its place. A top-level value [starts at its own statement](../conformance/level-3/references/module-statements.fa), in the storage that functions read. Only a value that something needs earlier gets an initializer. The [order of the calls](../packages/checker/src/startup/order.rs) tells which ones, and the program is checked again with them. A test starts with fresh state. The [entry role](../packages/checker/src/entry.rs) determines whether to run statements, call an application function, return a configuration value or just check a module. An application accepts no parameters or one `Array<String>` and returns `Void`, an exit status of type `Integer` or `Never`. The configuration schema supplies typed defaults. Field origins distinguish a supplied option from an omitted one as the value passes through a spread, call or binding.

### 7.2 Generic declarations and applications

A [template](../packages/checker/src/generics.rs) records its declaration scope, enclosing type when present, ordered parameters and body. A specialization uses the declaration identity and its arguments. The checker reserves the concrete type or function before checking its body. A recursive call with the same arguments reuses it. Two instantiations of a block can bind the same spelling to different types. The scope and owner in the key keep their nested declarations separate.

- **Inference** starts with explicit arguments. The [inference pass](../packages/checker/src/generics/inference.rs) relates the result to its expected type and the parameters to supplied arguments, including a receiver or a union payload. A callback can wait until the other arguments fix its expected signature. A contextual type can thus determine the type of a literal. After inference, read defaults and check constraints in declaration order. A type parameter that stands only for the errors of a callback is `Never` when [this one can't fail](../conformance/level-2/generics/errors-of-a-callback.fa), so the call can't fail either. A union constraint must select one alternative. An object constraint can require public fields and methods.
- **Value arguments** are closed expressions of an exact type. The [constant reader](../packages/checker/src/generics/constants.rs) keeps the contents of tuples, records and collections. Dependent bounds use the earlier arguments. The [empty-range cases](../conformance/level-2/generics/empty-ranges.fa) cover a zero capacity and the resulting uninhabited type.
- **Unused declarations** still undergo [checks under their constraints](../packages/checker/src/generics/declarations.rs). Each unconstrained type receives its own opaque identity. A union bound contributes one choice per member, subject to the depth limit. The checker validates independent bounds and defaults even after a value parameter. It defers a body that needs a concrete constant and evaluates a type function at its application. The abstract instances used for declaration checks stay out of the executable program.
- **Callbacks with their own type parameters** are accepted on named function parameters. The [callback checker](../packages/checker/src/generics/callables.rs) checks the required constraints and records the concrete calls made by the recipient. Each call receives a matching function, including any captures from the caller. The checker remembers the answer for each list of arguments, also an error, so a [loop](../packages/checker/tests/cases/generics/instance-in-loop.fa) that rehearses its body asks for it once. The recipient reads only the signature of a matching function. Each pass of a [loop](../packages/checker/tests/cases/generics/callbacks-in-loops.fa) or of a recursive function therefore checks the code of the argument again with its own facts and keeps the recipient. A general-purpose stored function needs a concrete signature.
- **Named partial applications and compositions** inherit the [remaining parameters](../conformance/level-2/generics/remaining-arguments.fa) of their first function. Explicit arguments and bound values fix some positions. The next call sees only the open positions. A chain checks later steps against the preceding result in the scope that declared the chain.

[Type functions](../packages/checker/src/type_functions.rs) compute types during checking. The built-ins inspect collections, public record fields and keys, literal strings, parameter names and results. A direct call returning [`Type<parameter>`](../conformance/level-2/generics/returned-parameter.fa) can preserve the full type of the argument. Its written parameter still determines which fields the body can read. A second check with the supplied type detects a write that would invalidate the promised result.

### 7.3 Methods, alternatives and literals

An [instance method](../packages/checker/src/functions/methods.rs) has an unannotated `self` first. A method without `self` is selected on the type. The declaring type supplies the scope for `Self`, nested types, private members and the bindings of a generic owner. A [common method](../conformance/level-2/methods/common.fa) on a union resolves separately on each alternative. The checked expression holds the receiver once, selects its branch, checks the call with that branch's defaults and joins the results. Safe access skips the remaining work on the absent path.

The checker [registers a destructor](../conformance/level-3/destroy/signature.foreign.fa) on the declaring type so that cleanup can call it. A [function or data field](../conformance/level-2/methods/destroy-name.fa) can still use that name.

Named union members retain a declaration identity through aliases, subsets and generics. Two declarations can present the same printed name and still require different tags. A [type difference](../conformance/level-2/type-difference) selects existing alternatives, restricts enumeration members or cuts integer intervals without changing the representation of the surviving integers. Removing every alternative yields `Never`.

[Generic and local errors](../conformance/level-2/generics/error-values.fa) can appear after a signature has used `Error`. Narrowing facts refer to the positions of union members. When a check discovers more errors, [the checker](../packages/checker/src/check.rs) repeats it with those positions reserved. A reservation includes any literal and whether the data contains a function, so equality and table keys get the same checks in either declaration order. Resolving the declaration fills in the data, rejecting a cycle through `Error`. Each pass starts with fresh scopes and the depth limit bounds the number of passes.

A context containing `Error`, even [after subtraction](../conformance/level-2/generics/error-remainder.fa), leaves room for a new specialization. Its constructor can infer arguments from the payload. A [stored handler](../conformance/modules/level-2/generic-errors) sees all concrete members across files. The checker saves that program and its diagnostics before validating generic bodies. Any extra members required for [symbolic instances](../conformance/level-2/generics/unused-error.fa) affect only declaration checks.

[Boolean and floating-point literal types](../conformance/level-2/literal-types) distinguish alternatives by value. Comparisons, branches, field reads and stores share the same interpretation. The two floating-point zeros compare equal. A record field can distinguish alternatives even if their other fields agree. A write invalidates facts about the replaced path.

### 7.4 Calling and storing functions

The [signature of a function value](../packages/checker/src/checked.rs) gives its parameters, result, errors, variadic convention and contract. A direct call can also use names and defaults. An indirect call takes positional arguments. A variadic call collects its trailing arguments and spreads into the final array. A lambda uses its expected signature to fill in omitted types and can ignore trailing parameters. A generated adapter converts inputs and results when their representations differ and checks the preconditions and guarantees of the destination signature.

A [console call with spreads](../conformance/level-2/console-spreads.fa) uses the same item traversal as a list literal. It formats each supplied item and joins the strings with one space. An empty spread adds no separator. The line goes to its destination only after all the arguments have completed. A stored console function can receive a variadic signature, with the final array supplying the individual items.

Inferring a function's result also follows calls made by a nested function. A [cycle through a callback](../conformance/modules/level-2/inferred-callback-cycle) requires a written result just like a direct recursive call. An [explicit result](../conformance/level-2/typed-callback-cycle.fa) breaks the inference cycle. A callback still checks its own guarantees and errors.

A [local declaration](../conformance/level-2/local-functions.fa) can read current bindings on a direct call. Storing a closure saves its captured values. Each evaluation gets its own environment, including each iteration of a loop. A callback that is [only called or forwarded](../conformance/level-2/borrowed-callbacks.fa) can see current values. A parameter that can escape needs the stored form. The checker records the function and the values to capture in both cases. The engines see only the resulting IR operations.

[Partial application](../packages/checker/src/functions/partial.rs) saves the supplied arguments in source order. The wrapper supplies those values in parameter order and exposes the remaining inputs. [Composition](../packages/checker/src/functions/composition.rs) checks each following step against the preceding successful result. Errors leave the chain immediately. A named chain retains the step list used for indexing and slicing. A function read through an ordinary signature can run without this list.

A [contract](contracts.md) identifies each observed public field by parameter position and a path of names. The checker saves its identity when it checks the argument. Reordering fields or [narrowing map values](../conformance/level-2/tables/projected-contract.fa) preserves the corresponding observation. A write in a later argument replaces only the caller's current identity. The contract still describes the argument already evaluated. Proofs of postconditions use a separate copy of the facts. These checks do not add runtime assertions.

### 7.5 Binding patterns

[Destructuring](../packages/checker/src/destructuring.rs) holds the source once and produces ordinary bindings. It selects tuple positions, public object fields or array items in pattern order. A nested pattern receives the selected part. Rest bindings receive the remaining fields or items. A default is available in declarations and parameters and runs only when needed. Names introduced by the same pattern must be distinct.

[Array patterns](../conformance/level-2/destructuring/arrays.fa) need the same bounds proofs as individual reads. A checked failure can propagate with `try let` or `try mutable`. An iteration accepts object and tuple bindings. A branch binds the narrowed subject or the payload of the selected member. Bindings keep known intervals for parts of [immutable literals](../conformance/level-2/destructuring/literal-facts.fa). A module pattern shares its source across the names read by an entry.

### 7.6 Maps and sets

A table type pairs its collection kind with the type of an entry. A set stores items. A map stores key and value pairs. The key must support equality. [Known duplicate map keys](../packages/checker/tests/cases/tables) in a literal produce `CL006`. At run time a repeated key replaces its value in place and a set keeps one occurrence of an item. Membership and equality follow the key rules, while iteration follows insertion order.

The key type and collection kind must agree on assignment. [Map values](../conformance/level-2/tables/value-narrowing.fa) can narrow structurally under that condition. The checker emits a collection conversion when the entry types require it. The number of entries stays the same. A conversion that deliberately changes keys must rebuild the collection with `from`.

A successful membership test can prove that [a lookup](../conformance/level-2/tables/map-index.fa) of the same stable key will succeed. Without proof a missing key can raise `KeyNotFound`. A change to the key or the table can invalidate the proof. A map iteration exposes the value for writes when its source is writable. The key stays fixed.

[Callbacks](../packages/checker/src/callbacks.rs) receive the inputs of the selected collection operation. A map supplies the key and value as separate parameters. The checker chooses the result collection or accumulator and accounts for errors from the callback. Lowering receives the order of the operands and the checked operation, including the distinction between replacing a collection and editing it in place.

## 8. Level 3

### Local references

[Module resolution](#71-files-and-startup) handles an alias of a declaration. A [place binding](../packages/checker/src/references.rs) waits for the statement where the local, its type and its current flow facts are known. `copy expression` evaluates a value once. A copy cannot supply a place to `use`.

A reference records its owner, the path from that owner, the stored type, the last owning edge and the current designation. A new alias of a [movable reference](../conformance/level-3/references/reuse.fa) keeps the location selected at declaration. Write access follows the place even when the alias can be redirected. A method that changes the place [selected by a call](../conformance/level-3/references/selected-receivers.fa), as in `groups.getOrInsert(key, []).push(1)`, first names it like `use`. A [pattern](../conformance/level-3/references/pattern-once.fa) binds the source once and each leaf borrows from that place.

An [optional slot](../conformance/level-3/references/payload.fa) keeps its declared layout across a narrowing. An explicit non-optional type borrows the present payload. Replacing the enclosing optional invalidates the payload and its descendants. A [lookup](../conformance/level-3/references/optional-lookup.fa) or [search](../conformance/level-3/references/find.fa) may designate nothing. A [typed reference](../conformance/level-3/references/typed-lookup.fa) can name the owner inside an optional. Reading it then gives `none`. Writing requires a presence proof, and a [new designation](../conformance/level-3/references/optional-reuse.fa) discards the old proof.

### Flow of a reference

The [reference facts](../packages/checker/src/references.rs) travel with ordinary flow facts. A replacement keeps inline fields and invalidates paths through owned storage below it. Each index carries its [normalized range at selection time](../conformance/level-3/references/known-indices.fa), even if a later index changes the variable. A [suffix removal](../conformance/level-3/references/preserved-items.fa) preserves indices strictly before the first possible removal. A write through an alias updates facts for the root and forgets affected projections. A branch join keeps possible invalidations and combines possible index ranges. The [loop rehearsals](#65-loops) propagate those changes over back edges as well.

A `mutable use` can designate different fields, keys or slices on different paths. Its [targets](../packages/checker/src/references/targets.rs) are a set, and each operation must be valid for all of them. A new alias [freezes](../conformance/level-3/references/frozen-path.fa) the set.

A [structural reference](../conformance/level-3/references/structural.fa) shows fewer fields than its owner has. The [view](../packages/checker/src/access/views.rs) changes the names the body can use. Facts, effects and invalidations keep the positions of the original layout, so a write through the view reaches the facts of the owner.

### The interface of a function

A caller never reads the body of a function. Each signature holds an [access interface](../packages/checker/src/access.rs), in terms of parameter positions, field names and declared module values:

| Part | Content |
| --- | --- |
| Changes | Paths that a call may write or invalidate |
| Result owner | The [owner of a returned reference](../conformance/level-3/references/returned.fa), with the path a checked body proves below it |
| Dependent parameters | The [parameters that designate a place](../conformance/level-3/references/dependent.fa) inside another one |
| Requirements | The types the function needs from its caller's scope |
| Loans | The module values it lends to a callback |

The interface travels with a function type, a generic application, an [adapter](../packages/checker/src/access/binding.rs) and an [export](incremental-compilation.md#what-crosses-a-module-boundary). A conversion between function types [compares it](../packages/checker/tests/cases/effects/stored.fa): the destination must declare every change and requirement of the source, and the same owners.

### Effects

An effect is a root, a path and whether the place can disappear. A step selects a field, the count or the capacity of a collection, or a selection of items. A selection keeps symbolic indices such as a parameter or a length plus a constant, so `mutates items[index]` [leaves its neighbours alone](../conformance/level-3/effects/index.fa).

1. **In a body**, each write on a parameter, a provider or a module value becomes an [effect in the public vocabulary](../packages/checker/src/access/changes.rs). A function with a block and no expression body checks it against its `mutates` and `invalidates`. A private expression body adds it to its inferred interface. A private value of another file has no name in a signature, so [a block adds it too](../conformance/modules/level-6/private-values-in-block-bodies/), and the callers read this body first. The [names in the syntax](../packages/checker/src/unwritten_changes.rs) say which functions need it. [Recursive groups](../packages/checker/src/functions/cycles.rs) repeat until [no interface grows](../conformance/level-3/effects/recursion.fa). A path that keeps growing covers its whole root.
2. **At a call**, the [paths are resolved](../packages/checker/src/access/calls.rs) against the arguments before the first write. Every change then applies to the caller's facts and references, on the failure edge as well.
3. **Each part of a variadic argument** is a separate place. An effect on `values[2]` is [translated](../conformance/level-3/effects/variadic-index.fa) to the argument or spread that supplied that item.

A changed argument needs a place that [stores the type of the parameter](../conformance/level-3/effects/unions-of-objects-refused.fa), because a conversion builds a temporary and its changes would be lost (`EF004`). Two object types have the same storage when they have the same fields in the same order: `state`, `readonly` and the default of a field are not part of it, also [inside a union](../conformance/level-3/effects/unions-of-objects.fa). A `readonly` field that the function could write by the type of its parameter [is refused](../conformance/level-3/effects/readonly-views-refused.fa) (`E-OBJ-10`).

An append keeps the items of a growing collection where they are, so it changes only the count. A map write [names its key](../conformance/level-3/effects/map-value.fa), and a removal invalidates only what that key designates. An operation that holds an entry [accepts a write of another key](../conformance/level-3/references/held-entries.fa). A key that may be the same counts as the same. Otherwise an engine that keeps the old value and one that reads the entry again would print different results. A removal is refused, because it moves the entries that follow. Only a [named reference](../conformance/level-3/references/map.fa) finds its entry again by key.

### Arguments that alias

A changed argument is exclusive during its call. The [overlap check](../packages/checker/src/access/overlap.rs) refuses another argument, a captured local or a provider that reaches the same place (`REF013`). A callee can also reach a module value through the functions it calls, so this part runs once all bodies are known. A `let` list or record [stands for the functions](../conformance/level-3/effects/known-code.fa) that its initializer names. Any other stored function counts as code that can use every module value [that a function names](../conformance/level-3/effects/unnamed-by-functions.fa), [under any name](#module-values-while-a-body-waits). The functions given by the arguments count only when the called code [runs one of them](../packages/checker/tests/cases/effects/held-code.fa): a function that [stores its callback](../conformance/level-3/effects/registered-handlers.fa) in a list of the module does not run it. A number or a text is a copy for a local function or an event handler, which [can change where it comes from](../conformance/level-6/functions/texts-given-to-changing-functions.fa): the caller [keeps it](../packages/lowering/src/lib.rs) until the call ends.

What runs when a value ends counts too, because nothing in the code shows it: the destructors of the [values that a called function has](../conformance/level-3/destroy/lent-argument-errors.foreign.fa), and each [cleanup function](../conformance/level-6/cleanup/lent-values-errors.fa) of the program when one of these values can hold a `watch` block.

### Closures and callbacks

A closure that is called or lent [borrows its environment](../packages/checker/src/access/captures.rs). It can write a mutable local, and each call replays those writes on the facts of the enclosing body. A closure that is stored, returned or thrown owns copies, and a write to a capture is then `REF021`.

A callback may change more than its parameter type declares, as in `items.each((item) => { total += item })`. The checker [checks the receiver again](../packages/checker/src/functions/effects.rs) with the changes of that callback. The body is safe for the actual effects, and callers see them. One instance serves every callback with the same changes. A local function is [checked again](../conformance/level-3/effects/local-callback-effects.fa) in the environment of its declaration, also for a recursive call that gives another callback. A recursive call that would need such an instance inside its own group must declare the changes (`EFF021`).

An instance of a local function, for type arguments or for the changes of a callback, is a [hidden local](../packages/checker/src/generics/callables/locals.rs) of the body that declares the function. The bodies inside it capture this local like the function itself. Every instance so reads the [current captures](../conformance/level-3/references/generic-local-captures.fa), and a stored function takes its copies for all its instances at its declaration.

A callback with its own type parameters is [lent like any other](../conformance/level-3/references/generic-callback-captures.fa): the closures of all its instances together. Its type must declare the module values and the parameters that it changes (`EFF004`), because the receiver is not checked again for it.

### Requirements

A `provide` is a [lexical binding](../packages/checker/src/access/requirements.rs) found by type. A function receives its requirements as trailing borrowed parameters, sorted by the shape of the type. The call sites supply them, including through functions that only pass them on. The interpreter and JavaScript therefore see ordinary arguments. A private function without `requires` infers them. The entry must provide everything that remains (`REQ002`).

### Contracts over changes

An observation such as `stock.available` has one position at the entry of a call and one at its exit. `old` and `new` [select the position](../packages/checker/src/contracts/moments.rs) in an `ensures`. They exist only in the proof. A clause must use one of them for any place that a declared effect covers, and an unmarked operand is stable. At a call, the checker reads the entry facts, applies the changes, then [learns the guarantee](../conformance/level-3/contracts/stock.fa) about the exit. A [failure](../conformance/level-3/contracts/joins.fa) applies the changes and learns nothing. A default argument gives a summary of its own changes and results to the call that omits it.

### Recursive types

A declaration that reaches itself reserves its identity, completes it, and must have [a value of finite size](../packages/checker/src/objects/recursion.rs) (`MEM001`). An optional, another alternative or an empty collection ends the recursion. Printed names and diagnostics stop at the declared name instead of expanding it. The [lowering](intermediate-representation.md#recursive-types) gives each recursive type an entry in the layout table.

[Types that hold each other](../conformance/level-3/recursive/cycles.fa) are the same [in every program](../conformance/edits/packages.txt), whichever one it reads first. All those of a cycle keep the identity of their declarations. An entry of the table only needs some of them, chosen once the whole cycle is read: the checker goes through the unions, then the objects from the largest to the smallest, then the arrays, and keeps each one that still holds itself without going through those already chosen. The members of a union have different sizes, so a block for each one that holds the union keeps the others small. Two objects of the same size go by name.

### Categories of ownership

`Types::ownership` classifies a type once for the checker and the lowering. A type with a [destructor](../conformance/level-3/destroy/signature.foreign.fa) anywhere inside is unique. A collection, a recursive type and an open error are structures. Everything else is ordinary. The checker refuses what the type alone decides, such as a generic body that copies a unique `T` or an error that carries one (`MEM005`). The [ownership pass](lowering.md#5-ownership) decides moves and required copies, because they depend on the last use.

A conditional can give a resource of which its reader sees only some fields. The lowering [keeps the complete owner](lowering.md#5-ownership) as long as the borrow. The [checker](../packages/checker/src/access/inputs.rs) refuses the cases where this is impossible (`MEM003`): a branch that selects a resource from a place, one whose narrower owner would leave resources behind, and a place that [the call or the comparison converts](../conformance/level-3/destroy/converted-errors.foreign.fa) to another union of objects.

### Diagnostics of level 3

| Code | Cause |
| --- | --- |
| `REF001`, `REF002` | The reference was invalidated, or may have been invalidated on a path reaching this use. The diagnostic identifies the operation. |
| `REF003`, `REF007` | Repeating a still-valid `use` or redeclaring a `mutable use`. |
| `REF004` | A computed value has no place to borrow. |
| `REF005` | Only a `mutable use` can be redirected. |
| `REF006` | The type, storage layout, owner or write permission does not match. |
| `REF008`, `REF009` | A returned reference has no declared owner, or comes from another one. |
| `REF010` | A stored type declares a borrowed field or item with `in`. |
| `REF011` | A closure captures a `mutable use`. |
| `REF013` | Another argument, capture or provider reaches a place that the call changes. |
| `REF014`, `REF015`, `REF016` | A write targets a read-only element, another read-only alias or a view of text. |
| `REF020` | A dependent argument does not designate a place in the argument its type names. |
| `REF021` | A stored closure would write its own copy of a capture. |
| `REF022` | A write may have no destination. |
| `REF023` | A module value cannot keep a reference that a later call could invalidate. |
| `EFF001` | Evaluation would replace or redirect a selected place before the operation finishes. |
| `EFF002`, `EFF003`, `EFF004` | An invalidation or a mutation is not declared, or the declared paths do not cover it. |
| `EFF005`, `EFF006` | An effect names a scalar parameter, or a body assigns a parameter. |
| `EFF007` | A changed argument is not writable. |
| `EFF008`, `EFF009`, `EFF011` | An effect names no place, invalidates its whole owner or covers no change of the body. |
| `EFF016` | A body replaces an item of a variadic parameter or changes its collection. |
| `EFF021` | A recursive call lends a mutable module value to a callback without declaring its changes. |
| `REQ001`, `REQ002` | A call or the entry needs a value that no scope provides. |
| `REQ004` | The requirement is changed and its provider is immutable. |
| `REQ007` | A function type omits a requirement of the stored function. |
| `FN092` | A step after the first in a `then` chain declares an effect on its argument. |
| `MEM001` | A recursive type has no finite value. |
| `MEM002`, `MEM003`, `MEM004` | A value is used after its move, a unique value would be copied, or a structure needs an explicit `copy`. |
| `MEM005` | An error carries a unique value. |

## 9. Level 5

The [documentation](../documentation/advanced/concurrency.md) gives the rules for the user, and [section 3.5 of the IR](intermediate-representation.md#35-tasks) the turns and the cancellation. The checker decides which calls wait, what each task receives and which errors its outcome has. The places that a task uses until it ends belong to a [later pass](lowering.md#loans-of-tasks-and-observers), once each function has its final code.

### Async functions and `await`

`async` is a part of a signature and of a function type. A function that never waits [satisfies an async type](../conformance/level-5/await/function-types.fa), and the reverse is `FN063`: a call through the type would block without saying so. A lambda is async when its expected type is.

`await` [marks the calls](../packages/checker/src/tasks.rs) that give its operand: the call itself, or the one of each branch when the receiver is optional or has several types. A call that no `await` marks blocks. An async code is a function, a lambda, a `start do` block, a test or the top level of an entry. Anywhere else, `await` is `CONC014`. An operand that never waits is `CONC015`.

The `await` of a task names it, waits, then takes its outcome. The task leaves its place [without a move](lowering.md#5-ownership), so a field or a variable can be awaited too, and a later use is `MEM002`. A task that belongs to someone else can't be awaited: a loop variable, a borrowed parameter, a module value read by a function.

### Fresh tasks

An `await` can fail with `Cancelled` unless the task is [fresh](../packages/checker/src/tasks/fresh.rs): this code made it and nothing cancelled it. The body remembers which locals hold fresh tasks only. A `mutable` local never does. A collection does while each task stored in it is fresh. A [function that gives fresh tasks only](../conformance/modules/level-5/returned-tasks) tells it to its callers, except in a recursive group. A task of the top level that a function names is received, since this function can cancel it.

### What a task receives

`start` [evaluates its operands](../packages/checker/src/tasks/starts.rs) in the caller, including the omitted defaults. The errors of this part are those of the `start` expression, and those of the call go to the type of the task. The task then starts the function itself when it can receive every operand as it is and give the same outcome. Otherwise the checker writes a function for what is left of the call: the conversion of the result, a call through `?.`, the choice of a method, a closure to build, or a computed value that the task owns. This function [captures the local functions](../conformance/level-5/start/started-by-local-functions.fa) that the call uses and the places that it lends, as any function does, since [both can name one place](../conformance/level-5/start/two-names.fa). It receives the values that the task owns as arguments. For a detached task, it receives every value and declares the functions again with these copies.

| Argument | Kept task | Detached task |
| --- | --- | --- |
| A number, a Boolean, a text, an enumeration | A copy | A copy |
| A named structure or resource | Lent by place | Moves or needs `copy` |
| A computed value | Owned by the task | Owned by the task |
| A parameter that the function changes | Lent for writing, whatever its type | A unique value moves. Another one is `REF021`, because the change would be lost. |
| A reference into another argument, a requirement | Lent | `CONC017` |
| A [`derived` value](../conformance/level-6/derived/given-to-tasks.fa) | A number is computed at the `start`. A collection is lent, and the task can compute it again. | The present value moves or [needs `copy`](../conformance/level-6/derived/detached-tasks-errors.fa) |

A detached task handles its own errors (`CONC016`).

### Who owns an argument

A parameter whose written type holds a task [owns its argument](../packages/checker/src/access/taken.rs), unless the function changes it with `mutates`. The positions are a part of the interface of the function. A conversion between two function types that disagree is `E-TYPE-1`, and a lambda takes the owners of its expected type. A type argument never changes who owns a parameter, even through an alias: `(value: Item) => Void` borrows when `Item` is a task. The methods of collections lend their items to a callback, except `reduce`, whose callback owns the accumulator.

A call that takes an owner can't lend a part of it to another argument (`REF013`), nor to the code of a function given to the same call (`MEM002`).

### Module values while a body waits

Other tasks run at each wait and can change the module values. After an `await`, the body [forgets](../packages/checker/src/tasks/waits.rs) the facts about them and the references into them. A value that some function can change can't be lent to code that waits (`REF013`), nor be iterated by a loop that waits (`REF012`). For a value of the top level, only [a function or a block that changes it](../conformance/level-6/turns/values-given-by-the-top-level.fa) counts. A function that captured a reference into such a value lends it too, even for a number. A `derived` value of the body that reads such a value [counts as it](../conformance/level-6/derived/held-across-waits-errors.fa). Which values change is only known once every function is checked, so the top level checks these uses last. A call that gives the value to a task of its result says nothing here: the [loans](lowering.md#loans-of-tasks-and-observers) refuse it.

[Which values a function can designate](../packages/checker/src/function_names.rs) is needed earlier, before the bodies are checked, so it comes from the names in the syntax. A function of another file can write a path, as in `store.count`, and a [`use` can give the value another name](../conformance/level-3/effects/lent-by-another-name-errors.fa). Each name of a path and each name that an alias leads to therefore counts. A name that the function declares itself, like [the item of a loop](../conformance/level-5/await/loop-names.fa), stands for nothing outside. A name that this search misses can only make the check more careful.

A loop of an async function gives its turn at each round with `task.turn()`. A loop over a module value that can change keeps the thread, and so does a loop of the top level.

### Combined tasks and conversions

`Task.all`, `Task.any` and `Task.settled` are [written in the checked program](../packages/checker/src/tasks/combined.rs): a function takes the tasks, waits with `task.first` or `task.first_failed`, and builds its result. It runs as a task that owns the others, so its end cancels those that still run. The engines have nothing to know about them.

Two task types convert only when they are the same. A fresh task can also become a task of a wider type: another task owns it, waits for it and gives its outcome. An array of tasks never converts.

### Diagnostics of level 5

| Code | Cause |
| --- | --- |
| `CONC010` | `for parallel` on another target than native |
| `CONC014` | `await` in code that can't wait |
| `CONC015` | `await` of a call that never waits, or of a value that is not a task |
| `CONC016` | A detached task that can fail |
| `CONC017` | A detached task that would use a place, a reference or a requirement of its starter |
| `CONC018` | A task that can last longer than a place that it uses |
| `CONC020` | A blocking call that can wait, in a page or on Bun, reported by the [lowering](lowering.md#blocking-calls-that-can-wait) |
| `CONC021` | A shared value or a worker that would hold a unique one |
| `CONC022` | What a round of a parallel loop can't contain: `break`, `return`, `await`, a task or an observer. The [lowering](lowering.md#rounds-of-a-parallel-loop) reports those of a function that the round calls. |
| `CONC023` | A change that several rounds would share, reported by the [lowering](lowering.md#rounds-of-a-parallel-loop) |
| `CONC024` | A value or a requirement that can't cross to a worker or from it, or a `state` field that it can't show |
| `CONC025` | An action that uses a module value which can change or can't cross |
| `CONC026` | Workers whose actions could wait for each other, unless each wait goes through a field that nothing changes |
| `FN063` | An async function where the type says that calls don't wait |
| `REF012` | A loop that waits over a module value that other tasks can change |
| `REF013` | A use that conflicts with a pending task, or a module value lent to code that waits |
| `E-STR-12` | The text of a task |

## 10. Level 6

The [documentation](../documentation/advanced/reactivity.md) gives the rules for the user, and [section 3.6 of the IR](intermediate-representation.md#36-reactivity) the runs. The checker decides what an observer reads, which facts end when one runs, and writes the code that computes a derived value. The notifications belong to a [later pass](lowering.md#reactivity-pass), which reports a block that changes what it reads (`REA003`).

An **observer** is a `watch` block or a `derived` value. The checker reads both as [a lambda called where it is written](../packages/checker/src/observers.rs), so the code around a `watch` block has its effects, its facts and its errors by the ordinary rules of a call.

### What an observer holds

| Local of the code around it | What the observer has |
| --- | --- |
| A `state` or `derived` value, a mutable value with `state` fields, a parameter that holds an object or a collection, also one of an enclosing function | The place itself |
| A unique value | The place itself, which cannot move any more. A `derived` value refuses it when it is `mutable`, because its changes would not be seen. |
| Another local | A copy made at the declaration |
| A name for an item of a collection that can change | Nothing: `REF023`. The item could be gone at the next run. |

A local function or a callback that leaves an observer needs the place of what this observer follows, even of a number that its own code only reads. The checker [marks these captures](../packages/checker/src/observers.rs), and each local function remembers them with [the places that it reads](../packages/checker/src/scopes.rs), its own and those of the functions that it calls. Such a function [can't be kept as a value](../packages/checker/tests/cases/reactivity/kept-functions.fa), because it would take a copy (`REA006`). Neither can a lambda that calls it. A function that only reads a number [can be kept](../conformance/level-6/functions/kept-functions.fa), also when another one follows this number.

A function that calls a local function captures it by its name. The checked program keeps it so, and the lowering finds [which places both need](lowering.md#3-expressions).

A copy is written as such in the checked program, so the lowering has no choice to make. The body of an observer starts without any fact about the places that it follows.

### Facts between two runs

- **The declaration** of a `watch` block forgets what the block changes, like a call.
- **Each `await`** forgets it again for the blocks of the function that [still live](../packages/checker/src/tasks/waits.rs). A place selected before the wait is lost too, as in [`rows[1] = [await two()]`](../conformance/level-6/facts/held-across-waits-errors.fa). A block written as a statement ends with its scope, and one whose subscription is held can last as long as the function.
- **A call that gives a subscription**, or stores one in a place that it changes, can leave a block that still lives. So can a callback given to a method, as in `names.map((name) => watch { … })`. What this call can change [is forgotten](../packages/checker/src/observers.rs) again at each `await`, except the local value that keeps the subscription: a block can't change it, since it would outlive it.
- **A loop that waits** over a place that such a block changes is `REF012`, and an async call that receives this place is `REF013`.
- **The top level** also forgets, at an `await`, the facts about the module values that a function names. Which functions a pending block calls is not known yet when this code is checked. A value that [only observers name](../conformance/level-6/turns/values-given-by-the-top-level.fa) loses what these observers change, and nothing else.

### Derived values

[A `derived` value](../packages/checker/src/observers/derived.rs) is not a place. A change of what it reads ends the facts about it at once, and a loop over it refuses such a change (`E-LOOP-4`). The checker knows the locals and the module values that its code names. A call to another function of the program can read any module value, so each of their changes counts.

Its code can only compute: [no effect, no failure, no wait](../packages/checker/src/observers/derived.rs), and no `mutable` module value (`REA002`). It cannot say that a stored function given to it is pure, because the type of a function does not tell what it prints.

The checker completes this code. It computes the next value, compares it with the one kept, stores it, and tells whether it changed. Only a type without any part is compared: a number, a string, a Boolean, an enumeration, a union of these, or a [named union whose data is one](../conformance/level-6/derived/equal-members.fa). The cost of comparing a collection would depend on its size, so a new one always counts as a change.

A cycle is refused on each of its values (`REA001`), over every branch and every function called.

### Cleanup functions and subscriptions

The last expression of a `watch` block can be its cleanup function, a stored closure with its own copies. A closure names a module value directly, but this one also [copies the reactive ones](../packages/checker/src/functions/environment.rs): the run that it ends saw these values, and the next one starts because they changed.

It runs at the end of the block, which nothing in the code around it shows. It can therefore change a module value only when the block is a statement of the top level, which ends with the program, or of a component, whose creation counts as a change of every module value. A write to its own copy of a reactive value would be lost, so it is `REF021`: only a function that it calls can change this value.

A `Subscription` is a unique value. `stop()` moves it into a block that ends at once, so no engine has a special case for it. Like a task and a function, it has no text (`E-STR-12`) and no equality (`E-CMP-1`).

### Module values

A `watch` block of a file starts with the first module value that it reads, in the [order of initialization](../packages/checker/src/startup.rs). A block that reads none would never start, which is an error. `state` and `derived` values cannot be exported nor declared in a namespace.

### Diagnostics of level 6

| Code | Cause |
| --- | --- |
| `REA001` | Derived values that read each other |
| `REA002` | A `derived` value that does more than compute, or that reads a value whose changes it would not see |
| `REA003` | A `watch` block that changes what it reads, reported by the [lowering](lowering.md#reactivity-pass) |
| `REA004` | An observer that can fail |
| `REA005` | A `state` or `derived` value that is exported or declared in a namespace |
| `REA006` | An observer that can last longer than a place that it reads, or than the part that it follows, reported by the [lowering](lowering.md#loans-of-tasks-and-observers). Or a function kept as a value that reads a `derived` value, or whose observer follows a number, itself or through a local function |
| `CONC014` | An `await` in an observer |
| `REF021` | A cleanup function that assigns its copy of a reactive value |
| `REF004` | A `use` of a derived value |
| `REF012`, `REF013` | A loop that waits, or an async call, over a value that a live block changes |
| `REF023` | An observer that reads a name for an item taken outside |

### Components

The [component design](components.md#5-implementation) says why. The checker writes a component as functions and objects, so the next stages learn nothing.

| Of a component | In the checked program |
| --- | --- |
| The type of its elements | [An object](../packages/checker/src/components.rs) with one function without parameters for each property. No other object stands for it, and two components are two types. |
| `Element`, of `std.ui` | An object with one function for [each renderer](../packages/checker/src/components/renderers.rs) that the program loads. The conversion of an element writes closures that create an instance. |
| An instance rendered to a value | [A function](../packages/checker/src/functions/instances.rs) for each renderer that the program calls. Its parameter is the element, its locals are what the component declares, and its result is what the renderer gives. |
| A property, inside | A `derived` value that calls the function of the element |
| An instance on a display | [An async function](../packages/checker/src/components/display.rs) that receives the number of the instance, declares the same locals, and waits for ever. [A map](../packages/std/library/ui/Element.display.fa) gives the present element of a number. |
| A [mutable property](../packages/checker/src/components/mutable.rs), inside | A `derived` value, and a function of the element that writes the place |
| A `mount` block | A call after a turn, then a `watch` block that reads nothing and holds the cleanup function |
| `@render(element)` | A call of the function that creates the instance |
| A file for the platform | [A function without a body](../packages/checker/src/components/platform.rs) for each one that the program calls. It holds the package and the path of the file, its text without `export`, and the names that it exports, for the engine. [A scanner](../packages/checker/src/components/exports.rs) skips the comments, the texts, the templates and the regular expressions. |
| An entry that exports a component | An element without written properties, given to `run` of the library with the function that displays an element, or to the function of a `render.fa` |
| A [primitive](../packages/checker/src/components/primitives.rs) | A call of the exported function of its file, with the element and the rendered children |

A component also has a function for no renderer, which checks its body once. The program keeps it, since the lowering reports the errors of ownership.

**Lent functions.** A function that holds the places of a component is *lent*: the functions of an element, and each function that a component receives. `FunctionType.is_lent` is a part of its type. Its captures are the places themselves, so [it is not kept](../packages/checker/src/components/places.rs) by ordinary code (`CMP002`). An ordinary function can stand for a lent one. A lent one can only stand for the parameter of a function that calls it. A closure that is kept, or a task that nothing waits for, can't [use a lent value](../conformance/level-6/components/kept-code-errors.fa) either. An observer holds the place of a lent value, so the loans tell [when it lasts too long](../conformance/level-6/components/kept-blocks-errors.fa) (`REA006`). A function whose result holds an element receives its functions lent, as a component does.

**The tasks of a component.** An instance receives a hidden value, `%instance`: its number on a display, its element otherwise. A `start` that nothing keeps [finds it by this name](../packages/checker/src/tasks/owned.rs), gives the library a lent async function, and captures it through each closure in between. Each one copies the number, since a task can outlast the code that started it. In a cleanup function the name is absent, so the task is detached. A body that [waits](../packages/checker/src/tasks/waits.rs) forgets the facts about the places of the component, as about the module values.

**What an element captures.** The places at the top of the component, which last as long as it, and copies of the other locals, like [the item of a loop](../conformance/level-6/components/items.fa). The ownership pass does not know how long an element lasts, so [nothing takes a value](../conformance/level-6/components/moved-values-errors.fa) that a function of the component names before (`MEM004`). A `state`, a `derived` value, or a local function that changes something, declared in a block of the tree, is `REA006`.

**Events.** A lent function without a result has the effect *events* (`Root::Events`): [every module value and every place that a component declares](../packages/checker/src/access/events.rs). Creating an instance has it too, since the `watch` blocks of a component can call what it received. A call ends the facts about these places, and a loop over one of them refuses it (`E-LOOP-4`). An element whose function is only given and never called has no effect. In a program that displays, [the end of a task](../conformance/modules/level-6/ends-of-displays-errors/main.fa) has it too: `cancel()`, a task replaced or removed, the end of its scope. So does the end of a subscription, whose block can have started such a task. It can be that of a display, whose cleanup functions then run. No signature can write this effect, so a function with a block body [adds it to its own](../conformance/level-6/components/callers-errors.fa), as for a private value of another file.

**A change of a mutable property.** The checker treats the property as a local value that a statement changes: it copies the value, changes the copy, then gives it to the function that writes the place. A call that changes the property through a parameter does the same after the call. The facts about the new value stay, as for a `mutable` value. The place is [a path of fields from a value that lasts as long as the element](../conformance/level-6/components/mutable-properties-errors.fa) (`REF021`).

**The keys of a list of elements.** Each literal of an element holds a key, which names its place in the source. A `for` puts the position of the round, or the key or the value of the item, before the keys of its elements, those of a spread included. [A call that gives elements, or a name, puts its own place](../conformance/modules/level-6/display/cases/Calls.fa) before their keys when the program displays. A key that is not a number is written as in an array, with its quotes, so that [`"1"` and `1`](../conformance/modules/level-6/display/cases/SameTexts.fa) stay two rows. The library adds a number to tell equal keys apart, so an element that is placed twice, or made by a function called twice, gives two instances.

**A display in the memory of a session.** The checked code of a component depends on whether the program displays it, so [the settings of the memory](../packages/checker/src/memory.rs) say which `render.fa` files write `@render` or `@display`, and whether the entry exports a component. The whole text of a file for the platform belongs to its interface, and so do the properties of a component, since each file that creates its element writes them.

**Pure properties.** The code of a property, and a function given for a property that gives a value, only compute (`CMP003`). The check follows the calls, as for a derived value. Nothing provides a value to them: they [can't use `requires`](../conformance/level-6/components/requirements-errors.fa) (`REQ007`), nor can the body of a component (`REQ001`).

| Code | Cause |
| --- | --- |
| `CMP001` | A statement in the body of a component, two `render` blocks, a `render` block without exactly one expression, or a declaration in a primitive |
| `CMP002` | An element, or a function that a component received, kept in a `mutable` or `state` value, at the top level of a file, as an ordinary function, or by one. Or a function of a renderer that receives one of these, used outside the renderer |
| `CMP003` | A property, or a function that gives a value to a component, that does more than compute |
| `CMP004` | A primitive without a file for a renderer of the program |
| `CMP005` | A renderer or a file of it without the expected shape, two renderers with one name, a second renderer that displays, or `@render` or `@display` elsewhere |
| `CMP006` | A property that a primitive can't have, or a default for a mutable one |
| `CMP007` | An application that exports a component, and no renderer of the target or of the configuration to display it |

## 11. Level 7

### Iterators

A [chain](../packages/checker/src/iterators.rs) starts at `values()` or `keys()` and goes up the calls that read it: each `map`, `filter` or `firstValues` adds a step to it, without checking its arguments. The end of the chain checks them, once it has the source. Code that wants a value gets none, and `CL030` is reported there. No type stands for an iterator.

| Part of a chain | What the checker writes |
| --- | --- |
| Source | The place or the temporary, read once |
| Arguments of the steps | One local each, in the order written, before the loop |
| Round | A test for each `firstValues` that is full, then the steps on the item: `continue` when a `filter` refuses it, a new local when a `map` makes one |
| End | The loop of the same method on a collection, or the body of the `for` |

A method of a collection is the same traversal without steps. An item made by a `map` belongs to its round, so the end can move it. An item of the collection needs a `copy` to be kept, like in a method of the collection.

The callbacks run in turn. The end of the chain therefore applies the effects of all of them, then checks the references that each one uses. A `for` does it at each round, and also joins [what was known when a step skipped the body](../packages/checker/src/statements.rs). The errors of the steps go to the `try` written before the chain, or to the code around the loop.

### Pools

A pool is an [array with another storage](pools.md), so most of its rules are those of arrays. The checker adds three things:

- **The moments of the elements.** The references to a pool [carry the moment](../packages/checker/src/references/ages.rs) when their element was added. It stands where the index of an array item stands, so the comparison of two places is the same.
- **The removal of an element**, [a change of its own](../packages/checker/src/access/calls.rs): it ends the references to this element and to what it holds, and no other.
- **What a pool lacks**: an index, an order, a slice and a place in a key.

A columnar is a pool in every rule, with [items that must be objects](../packages/checker/src/arrays.rs) (`CL021`). It is a type of its own: a pool goes into a columnar with `Columnar.from`.

### Relations

[A side](relations.md) is no field: `person.friends` is found after the fields of a type, and becomes a read of the links beside the pool. A value that stands for a side that is a pool keeps [the element and the collection of its targets](../packages/checker/src/relations/links.rs) with it, for the method or the loop that reads it. Any other use reports `CL030`.

The sides of a type are checked once every type that it names is known. An error of a side is reported there, and the uses of this side report nothing more.

### Shared values

A [cell](threads.md) is a type without places: [the marks of the library](../packages/checker/src/cells.rs) declare it and open it, and nothing else in the checker looks inside.

A function of the library can be refused because of what the program gives it, such as a function that starts a task inside a lock. [The place that asked for it](../packages/checker/src/checked.rs) follows each function of the library made for given arguments, and the errors about its body are reported there. The names of the library stay out of these messages.

A [worker](threads.md#workers) is a cell too. [`actions.rs`](../packages/checker/src/tasks/actions.rs) holds its rules: the function of each action, what crosses, what an action uses and who waits for whom. `Worker { … }` is known by its place in a declaration, and stays an ordinary name elsewhere.

When the result of a generic function depends on the body of a lambda, the checker [tries this body first](../packages/checker/src/generics/inference.rs). If it has an error, this error is the one reported, not the missing type.

### Compile-time code

[Compile-time evaluation](compile-time.md) says how the checker asks for a value. In the checker, a [constant](../packages/checker/src/compile_time/constant.rs) stands wherever a value or an exact type is expected:

| Place | What the checker writes |
| --- | --- |
| Use of a number, a text, a Boolean, `none` or a member without data | Its literal |
| Use of any other constant | A read of its storage, which keeps what a test of the constant showed, also in a lambda |
| Bound, literal type, pattern, generic argument | The exact type of the constant (`TY008` when it has none) |
| Clause and predicate | The literal of a scalar constant, or of a scalar field of a constant |
| `@if` | The block of one branch. The checker never visits the other one |
| `@for` | [One block for each item](../packages/checker/src/compile_time/turns.rs), whose variable is a constant. An error in several rounds is reported once |

The [schema of a type](../packages/checker/src/compile_time/reflection.rs) and the [type of a schema](../packages/checker/src/compile_time/reconstruction.rs) follow [types at runtime](../documentation/types/types-at-runtime.md).
