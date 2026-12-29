# Code written for a type

A library function like `Json.parse<Value>` does something different for each type: it goes through the fields, the members and the items. The compiler writes this code **in Fa**, from the shape of the type. Everything after it is the ordinary pipeline: the check, the ownership, the three engines and the runs [while compiling](compile-time.md) know nothing of it. The lead decided it on 29 December 2026.

The alternative was a function of the library that goes through a [`Schema`](../documentation/types/types-at-runtime.md) while the program runs. It needs a value that can be of any type, and it reads the description again for each value.

## What the library writes

Three operations, that only the files of the library can name:

| Operation | Meaning |
| --- | --- |
| `@derivedRead<Value>(reader)` | read a `Value`, or throw a `JsonProblem` |
| `@derivedWrite<Value>(writer, value)` | write a value |
| `@derivedDefault<Value>(field)` | the default of a field, which can be private or an expression |

[`Json.fa`](../packages/std/library/json/Json.fa) calls the first two. The [reader](../packages/std/library/json/Reader.fa) and the [writer](../packages/std/library/json/Writer.fa) hold all that does not depend on a type: the written code is short, and calls them.

## One function for each shape

The [checker](../packages/checker/src/derived.rs) writes a generic function. Its text names the types inside it `P0`, `P1`, …, which are its generic parameters: `Array<User>` and `Array<Order>` have the same text, with two applications. Its name is the hash of its text. A type inside another one is a call of its own function, so a recursive type needs nothing more. The signature says all that a caller needs, so the check of a call leaves the body for later: types inside one another do not nest in the check.

1. The check reaches an operation and looks for its function in the hidden file `derived.fa` of `std`.
2. When it is missing, the check gives its text to the driver, with those of the types inside it.
3. The driver adds the texts to the file, and the check starts again, as for [a value to compute](compile-time.md#the-check-asks-the-driver-answers). A session keeps the texts for the next build.

A type that JSON can't hold is an error at the call that the program wrote (`JSON001`), even when the operation stands several calls below, in the library. The written code gives no warning.

## Choices of the JSON format

- The members of an anonymous union are told apart by the first byte of the value. Between texts or numbers, the literals and the ranges tell them. Between objects, the reader looks at the literals, the required fields and the kinds of their values. It never tries a member and comes back. A union whose members can share a text is refused.
- An object is read in the order of its text, in one pass, with one optional local for each field. The defaults are computed at the end.
- An error only holds its position in the bytes. The [library](../packages/std/library/json/errorAt.fa) finds the path, the line and the column by reading the text again, so a text without an error pays nothing for them.
- An integer written with a fraction or an exponent is read from its digits, never through a float, which would round it.
- A `when` has at most 100 arms, because each one nests in the code of those before it. An object with more fields has several.
- The names of the fields are known texts: the writer adds `"name":` in one piece.

## `@parseJson`

Two functions of the hidden file do the work:

```fa
function parsed = <text: String>(): TypeFromSchema<@schemaOf(text)> => @Json.parse(text)
function parsedAs = <Value, text: String>(): Value => @Json.parse<Value>(text)
```

[`schemaOf`](../packages/std/library/json/schemaOf.fa) describes the type of a text. The checker applies the first function, or the second one when the code around the call expects a type, and the result is a constant like any other.
