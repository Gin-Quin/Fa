# Compile-time evaluation

[Metaprogramming](../documentation/advanced/metaprogramming.md) gives the rules for the user: `static` values, calls with `@`, `@if`, `@for` and the reading of types. This document says how the compiler computes them. The lead decided it on 29 December 2026.

## The check asks, the driver answers

The checker needs a value that only a run gives: `static size = @measure(4)`, then `InlineArray<Integer, size>`. The interpreter runs the [IR](intermediate-representation.md), which comes after the check. The checker cannot depend on it.

So the check **asks**, as it does for [the files that it misses](driver.md#project-compilation):

1. The check reaches a compile-time expression. A literal needs no run: the checker reads it. For any other one, it looks for the answer in the table that the driver gave.
2. Without an answer, the expression has no type and no error, so [what uses it reports nothing](checker.md). The check notes the expression and goes on.
3. At the end, the check gives the driver a program with one entry for each expression that is ready: all the code that it can run is checked.
4. The driver lowers this program, validates it, and runs each entry on the interpreter. The answers are values, or an error with its place.
5. The check starts again with these answers. When it asks for nothing more, its result is that of the build.

A build takes one more round for each level of dependency: a value computed from a value that another call computes. A round that has something ready reports nothing, because an unknown value can hide an error or cause one. A round that asks for something and has nothing ready is the last one: the errors that it found explain why, or the values need each other (`META014`). A comparison of known texts, such as `std.build.target is "native"`, needs no round: the checker decides it.

This reuses the lowering and the interpreter as they are, so an expression gives the same value while compiling and in the program. The checker only computes by itself what it already knows without a run: literals, arithmetic of integers, and tests of a constant.

### Reading files

`@readFile` and `@readDirectory` ask in the same way: the checker gives the path and the source that names it, and the [driver](../packages/driver/src/reading.rs) reads inside the folder of the package. The path of an entry starts like the path of its folder, so the same source can read it. The check asks for the files of the `static` values before it reads the bodies, so this round is a short one. A session reads these files again and compares their contents before it reuses an answer.

### Tests

The body of an `@test` is one more question. Its failure is an error of the check (`TEST003`) at the name of the test, and nothing of it reaches the program. `@test skip` is checked and never asked.

## Values

A **constant** is a type of the checker and data: numbers, Booleans, strings, `none`, enumeration members, sets of flags, bytes, and the arrays, tuples, objects, maps, sets, options and named union members made of them. Anything else can't be `static` (`META015`): a function, a task, a reference, a value with a destructor. A text with half of a surrogate pair is refused too, because the program that comes out writes its texts in UTF-8.

An answer holds the data without a type, since each round has its own table of types. The checker knows the type of the expression without its value, and reads the data with it.

The data of a union names its member, so that a test of a constant narrows it as it narrows a `let`.

A use of a number, a text or another scalar writes it again as a literal. A collection or an object has one storage for the name that gives it, a value of the modules that nothing can change, and each use reads it. Two equal constants have two storages, so that a test of one says nothing of the other: a use that takes the value copies it, as for a `let`. The later stages know nothing of compile time.

A generic value parameter is the same constant, restricted to [exact types](../documentation/types/generics.md#type-parameters-and-compile-time-value-parameters). A constant of the block of a type function has no such limit, because it is not part of the name of an application.

## Names

`static name = value` is a declaration of its scope, like a type: it has no order, a function above can use it, and it is computed when something needs it. In a block, the scope belongs to one [specialization](checker.md) of its function, so a `static` can use a generic parameter.

A constant is read in the scope of the files, where the values of a body have no name. The checker first adds the names that the code around it declares, so that a parameter `a` hides a `static a` instead of giving way to it. Such a name has a type, which `Type<a>` reads, and no value (`META001`). A generic parameter and a declaration of the block around the code can have one name: the one declared further in counts, which their places in the source tell. A constant belongs to its place, to the generic arguments and to the rounds of the `@for` around it.

The variable of an `@for` is a binding of the body, like a generic parameter. Each item checks the body again.

What the condition of an `@if` tests of a constant gives it a narrower type **in the kept branch**, a stretch of the source. Everything reads this type there: the code, the expressions to compute, the functions and the types. After the `@if` the constant has its own type again. The rest of a function is checked for one value of the constant, and a test that this value makes useless must stay allowed, because it serves the others.

In code, the branch of an `@if` and each round of an `@for` are blocks. At the top of a file, they add their declarations to the file. The condition of such an `@if` only uses what stands outside an `@if` or in an earlier one, so that the names of a file never depend on themselves. The rounds of an `@for` would declare the same names (`MOD018`): there, it holds `watch` blocks and tests.

The [configuration](../documentation/architecture/configuration.md#configuration-at-compile-time) needs no rule of its own. The [driver](../packages/driver/src/settings.rs) writes `std.package`, `std.build`, `std.develop` and `std.test` as Fa files, whose namespaces hold `static` values. Each package of the build has its own `std.package`.

## Types as values

`@typeToString`, `@typeToSchema` and `TypeFromSchema` need no run: the checker knows the types.

- `Schema` and its parts are [files of the library](../packages/std/library/prelude/Schema.fa) in Fa, so a program uses them like its own types. A file of the `prelude` folder is a name of the prelude.
- A type has no memory of the alias that wrote it. A call that names a type gives this name. Inside another type, an object, a `Union`, an `Enum` or a set of fields has the name of its declaration, or of the first one when several give this type. Any other alias has none. In a schema, two different types with one name get a number after the first: `Node`, `Node2`.
- `Integer` and `Int64` have the same schema, and give `Integer` back.
- An object without its private fields or its methods is what a schema describes. `Errors` are not rebuilt: an error belongs to the function that declares it.
- An equal schema applied by the same declaration gives the same type.

## Marks

`@` marks where the compiler starts to run code. A call of a function of the program in a `static`, without this mark, is an error (`META016`): it would look like a call of the program. A declaration of the program named `readFile` hides the operation of the same name.

## Pure code

Only [pure code](../documentation/functions/defining-functions.md#pure-functions) runs while compiling. The check follows the calls of each entry before it gives it to the driver, and refuses (`META002`) code that:

- writes to the console, sleeps, starts or awaits a task,
- reads or changes a module value that is not a `let`,
- needs a requirement.

A `let` of a module can be read: its initializer runs before the expression, under the same rules.

## Limits

Each entry has 100 million steps, 128 MB of values and the depth of calls of the interpreter. A step is a statement, or 64 bytes written: copying a large value takes time too. The checker also bounds a constant (250,000 values, 200 levels of nesting), an `@for` (10,000 rounds) and all the rounds of a build (100,000). The error (`META003`) is at the expression and says which limit.

## Reuse between builds

A file with a compile-time operation is always checked again, and the value of a `static` is part of what its file [promises](incremental-compilation.md#processing-a-revision). A file never keeps an old value, since it has no record. The rounds that only ask for files [are shared between the parts](incremental-compilation.md#a-clean-build-in-parts) of a clean build, like the last one. The check of the whole program then reads again the functions that use a constant with a storage.
