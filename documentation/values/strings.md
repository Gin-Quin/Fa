# Strings

Strings represent text. They are written with double quotes only.

```fa
let greeting = "Hello"
```

Strings can span several lines, preserving the line breaks:

```fa
let message = "First line
Second line"
```

Everything between the quotes is kept as written, including the indentation of the following lines, unless the text [starts and ends on its own lines](#texts-of-several-lines). A line break in the source is always `\n` in the string, even in a file saved with Windows line endings (`\r\n`).

## Texts of several lines

A text of several lines is indented with the code around it when nothing follows its opening quote on the line and its closing quote is alone at the start of its own. The **closing quote gives the margin**: what stands before it is removed from the start of each line. The line break after the opening quote and the one before the closing quote are not part of the text either.

```fa
function definition = (name: String): String => {
	"
	define {name} {{
		ret void
	}}
	"
}

console.log(definition("a"))
-- define a {
-- 	ret void
-- }
```

To end the text with a line break, leave an empty line before the closing quote:

```fa
let page = "
	<h1>Fa</h1>

	"
assert page == "<h1>Fa</h1>\n"
```

Each line starts with the whole margin, with the same tabs and the same spaces. A line with less indentation, or with spaces where the closing quote has tabs, is an error (`E-STR-14`). A line that holds only spaces and tabs can be shorter than the margin: it is empty in the text.

```text
	let message = "
		Hello
	{name}       ← error: less indentation than the closing quote
		"
```

Only the source counts, and the text is ready before the program runs:

- A written `\t` or `\n` is never indentation nor the end of a line.
- The lines between the braces of an [interpolation](#template-strings) are code, and have no margin. A text written there has its own.
- A value with line breaks is inserted as it is: its next lines don't get the indentation of the line that holds it.

The rule is the same wherever a text can be written: a value, a literal type, a pattern, a key, a property of a component. A text with something beside one of its two quotes keeps everything between them, like the first example of this page.

`fa format` moves such a text with its code. The closing quote takes the indentation of the line where the text begins, and the lines follow it, so the value never changes. The code between braces stays as it is written. Every other text is left untouched.

JavaScript keeps everything that is between the backticks of a template, the indentation and the two line breaks included. The rule of Fa is the one of Swift and C#, with the ordinary quotes.

## Mutability

`String` is an ordinary value: assignment never needs `copy`. An object containing strings but no collection or unique value is ordinary too. The sequence is immutable; changing a `mutable` string variable, including with `+=`, replaces its value and leaves previous values unchanged. See [memory management](/advanced/memory-management#ordinary-values).

```fa
mutable name = "Ana"
let previous = name
name += "!"
console.log(previous, name) -- Ana Ana!
```

```fa
let immutableValue = "You can't change me"
mutable mutableValue = "But you can change me"
```

## Escapes

Use a backslash to escape a character.

```fa
let escaped = "Quote: \" Backslash: \\ Newline:\n Tab:\t Null:\0"
let hex = "Byte: \x41"
let unicode = "Unicode: \u{1F600}"
```

Supported escape sequences:

- `\\` backslash
- `\"` double quote
- `\n` newline, `\r` carriage return, `\t` tab, `\0` null byte
- `\xNN` an ASCII character, from `\x00` to `\x7F`
- `\u{...}` Unicode code point, 1 to 6 hexadecimal digits

A literal is always well-formed Unicode: `\x80` to `\xFF` are errors (use `\u{...}`), and so is a `\u{...}` that is not a Unicode scalar value (a surrogate, from `D800` to `DFFF`, or a value above `10FFFF`). Any other character after a backslash is an error.

A string literal **type** also always holds a well-formed string. A compile-time string value containing a lone surrogate has the type `String`; its exact literal type is not kept. Trying to use that value as a literal type, directly or through `Schema.StringLiteral` and `TypeFromSchema`, is an error: use `String`, or make the value well-formed first.

A runtime `Schema.StringLiteral` is ordinary data; an unknown runtime payload is not required to be well-formed until a schema becomes a type. Known compile-time schema construction is checked too.

## Template strings

Any string can interpolate expressions with `{}`:

```fa
let name = "Fa"
let welcome = "Hello {name}"

let a = 2
let b = 3
console.log("{a} + {b} = {a + b}") -- "2 + 3 = 5"
```

There is no separate template string syntax and no backticks: every string is a template string.

To write a literal brace, double it. A lone `}` is an error, like a lone `{`:

```fa
let literal = "Braces: {{ and }}" -- "Braces: { and }"
```

The braces hold any expression, including strings and object literals: the string continues after the `}` that matches the opening `{`, and quotes inside the braces start a nested string.

```fa
let label = "Name: {user.name ?? "anonymous"}"
let origin = "Origin: {Point { x = 0, y = 0 }}"
```

Interpolated values are converted with their `toString` method, which every value has except functions, tasks and the built-in owners and handles (see [type conversion](/types/type-conversion)). Each part is converted to its text when it is evaluated, in the written order: a later part that changes a value does not change the text of an earlier one, so `"{items} {grow(items)}"` prints `items` as it was before `grow`. Numbers print as in JavaScript (see [printing numbers](/values/numbers#printing-numbers)), and composite values in Fa notation, with the strings they contain quoted: `{ name = "Ana", scores = [1, 2] }`, `(1, "one")`, `Shape.Circle { radius = 1 }`, `none`.

`console.log` prints its arguments the same way, separated by a space, followed by a newline: `console.log("Total:", 3)` prints `Total: 3`.

## Strings are JavaScript strings

A `String` behaves exactly like a JavaScript string, on every target: it is a sequence of **UTF-16 code units**. `length`, indexing, slicing, the positions of `indexOf` and the order of `<` all count and compare code units, as in JavaScript. The same code gives the same result in the browser, on a server and at compile time.

A character of the Basic Multilingual Plane (Latin, Greek, Cyrillic, Chinese, Japanese, Korean…) is one code unit. Any other character, like most emoji, is two: a **surrogate pair**.

```fa
assert "héllo".length == 5
assert "日本語".length == 3
assert "😀".length == 2  -- one code point, a surrogate pair
assert "🇫🇷".length == 4 -- two code points, one flag on screen
```

Three other ways to see a string are explicit:

| View | How | Use it for |
| --- | --- | --- |
| Code points | `for character in text`, `codePoints()` | walking the text without ever cutting a surrogate pair |
| Grapheme clusters, what a reader sees as one character | [`characters()`](#grapheme-clusters) | cursors, truncating a text for display |
| UTF-8 bytes | [`toUtf8()`, `utf8Length()`](/values/bytes) | files, the network, limits expressed in bytes |

There is no character type: one character of a string is a `String`.

## Length

The `length` property is the number of UTF-16 code units. It is `O(1)`.

```fa
let text = "héllo"
assert text.length == 5
```

`utf8Length()` is the number of bytes of the string once encoded in UTF-8, without encoding it: the size that a file, a database column or a protocol counts.

```fa
assert "héllo".utf8Length() == 6
assert "😀".utf8Length() == 4
```

## Indexing

Index a string with `[]` to get the code unit at that position, as a `String` of length 1:

```fa
let name = "Fa"
let first = name[0] -- "F"
assert name[0] == "F"
```

You can also use ranges and negative indices. Slicing with a range copies the selected code units into a new `String`:

```fa
let someString = "hello"
let middle = someString[1..3]      -- "el"  (end-exclusive)
let inclusive = someString[1..=3]  -- "ell" (end-inclusive)
let fromSecond = someString[1..]   -- "ello"
let last = someString[-1]          -- "o"
```

Negative slice endpoints are normalized from the end. A start equal to `length` is allowed; reversed normalized bounds give an empty slice, and `""[..]` succeeds. An inclusive end must designate an existing code unit: `"ab"[0..=2]` is rejected, while `"ab"[0..2]` is valid. Certain invalid bounds are compile errors; unproven ones are checked at runtime.

Ranges follow the same rules everywhere in Fa: `..` excludes the upper bound, `..=` includes it. See [ranges](/values/ranges).

As with collections, an index or a range that the compiler cannot prove to be in bounds `throws IndexError` (JavaScript gives `undefined` instead). Use `get` to receive an optional:

```fa
let unit = try text[index]      -- throws IndexError if `index` is out of bounds
let maybeUnit = text.get(index) -- String?
```

See [errors](/values/errors) and [optionals](/values/optionals).

`get` and `codeUnitAt` use the same negative indices as `[]`: `"ab".get(-1)` is `"b"`. Outside the bounds, `get` returns `none` and `codeUnitAt` throws `IndexError`.

A string has no item assignment: `text[0] = "x"` is an error, including through an alias of that item. Build a new string and assign the owner instead.

`codeUnitAt(index)` gives the code unit as a number (JavaScript's `charCodeAt`), which is what a lexer compares:

```fa
let digit = "7"
assert digit.codeUnitAt(0) == 55
```

### Slices

`let` copies the selected code units. To refer to them without copying, declare a **slice** with `use`: a reference into the string, like an [alias](/values/declaring-values#references-with-use). A slice of `text` has the type `String in text`.

```fa
mutable text = "hello world"

use word = text[0..5] -- a slice: no copy
console.log(word) -- "hello"

text += "!" -- mutates `text`: it may reallocate its storage
console.log(word) -- error: `word` was invalidated: declare it again with `use word = text[...]`
```

A string owns its storage, so any mutation of the string invalidates its slices: appending to it, or replacing it, as in `person.name = "Bao"`. See [mutations](/advanced/owned-references#mutations).

A slice is a view of a range of code units, not an independently replaceable string. Assigning the whole view, with `word = "other"` or `word += "!"`, is an error, even for a `mutable use`. Replace the owning string instead, or reseat a `mutable use` reference with `reuse`.

A view has no structural operations: `word.reserve(8)` is an error on a `use` slice. Change or reserve the owning string, then `reuse` the view.

### Surrogate pairs

An index or a range may fall between the two code units of a surrogate pair. As in JavaScript, this is not an error: the result holds a **lone surrogate**, half of a character.

```fa
let face = "😀"
let half = face[0]  -- a lone surrogate

assert half.length == 1
assert not half.isWellFormed()
assert face[0] + face[1] == face -- the two halves make the character again
```

A string with a lone surrogate is not valid Unicode text. It can be stored, compared, sliced and concatenated like any string, but it has no UTF-8 encoding: [`toUtf8()`](/values/bytes#text-and-bytes) and every output (`console.log`, files, the network) write the replacement character `U+FFFD` (`�`) in place of each lone surrogate. `isWellFormed()` tells whether a string has none.

Lone surrogates only come from cutting a pair, or from JavaScript code that produces one: a literal can't contain one, and [decoding bytes](/values/bytes#text-and-bytes) never creates one. To walk a text that may hold characters outside the Basic Multilingual Plane, iterate over it rather than indexing it.

## Iterating over a string

A `for` loop over a string visits its **code points**, each one as a `String` of one or two code units. It never cuts a surrogate pair, like `for…of` in JavaScript.

```fa
for character in text {
	console.log(character)
}
```

The optional index is the position of the code point in the string, in code units, so it is a valid index for `text[index]` and for slicing. It advances by 2 after a surrogate pair:

```fa
for character, index in "a😀b" {
	console.log("{index}: {character}") -- "0: a", "1: 😀", "3: b"
}
```

A lone surrogate is visited as it is, a `String` of one code unit.

## Grapheme clusters

What a reader perceives as one character may be made of several code points: an `e` followed by a combining accent, an emoji with a skin tone, a flag. These are **grapheme clusters**. `characters()` splits a string into them, each one as a `String`:

```fa
let flags = "🇫🇷🇩🇪"

assert flags.length == 8
assert flags.characters().length == 2

let accented = "e\u{301}" -- an `e` and a combining accent
assert accented.length == 2
assert accented.characters().length == 1
```

Grapheme segmentation and case conversion depend on Unicode tables: the segmentation follows the Unicode rules (UAX #29) of the Unicode version supported by the compiler, and, on JavaScript targets, of the JavaScript engine (`Intl.Segmenter`). Position-based operations work on code units: a search can match a part of a grapheme cluster (`"e\u{301}".includes("e")` is `true`), as in JavaScript.

`==` compares the code units exactly, with no Unicode normalization, as in JavaScript: `"é"` written as one code point is not equal to `"e\u{301}"`.

## String API

Text entering through an operation that declares no decoding error, including command-line arguments, environment text and `CString.toString()`, is decoded as `String.fromUtf8Lossy`: invalid UTF-8 becomes one `U+FFFD` per maximal invalid subpart, following WHATWG. Such input never stops the program. `String.fromUtf8` and `File.readText` remain strict and report their declared error. Read bytes when their exact values matter.

The string API is the JavaScript `String` API, with a few differences that don't change what a position means: an unproven index throws instead of giving `undefined`, `indexOf` returns an optional instead of `-1`, and no value is converted to a string implicitly. See [string operations](/operations/string) for the list of methods.

`String.compareLocale` is available only at runtime: it depends on the locale data of the machine running the program and cannot be evaluated at compile time.

## Capacity and reservation

A `mutable` string that grows, with `+=`, keeps room for more bytes: its **capacity**, like the capacity of a [collection](/collections/arrays#capacity-and-reservation). When you know how long a string will get, reserve the room up front.

`String.from(text, capacity = n)` copies a string and requests room for at least `n` bytes natively. The source must be a `String`; this is not an implicit conversion. A string exposes a read-only `capacity: Integer where self >= 0` property and `reserve(additional: Integer where self >= 0)`, returning `Void`:

```fa
mutable output = String.from("", capacity = 4096) -- room for 4096 bytes

for line in lines {
	output += line
	output += "\n"
}

output.reserve(1024) -- room for 1024 more bytes than its current byte length
```

Natively, `capacity` counts storage bytes, not UTF-16 code units: it is at least the current byte length, and an inline string has room for 23 bytes (11 on wasm32). A static string reports its byte length until a reservation or append gives it owned storage. `reserve(n)` takes a number of additional bytes, so no length has to be converted from code units: it makes room for at least the current byte length plus `n`, never shrinks and never changes the text. It requires a `mutable` receiver and declares `mutates self`, like an append: references into the string must be declared again afterwards.

On JavaScript, during compile-time evaluation and, for now, natively, the hints are ignored, `reserve` does nothing and `capacity` equals `length`. This keeps the property constant-time without measuring an encoding or inventing storage the engine does not expose. Use `utf8Length()` to measure an encoding, and `length` for code-unit positions. Capacity is a storage hint, not a portable limit: only `capacity >= length` holds on every target (see [capacity and reservation](/collections/arrays#capacity-and-reservation)). Copies need not preserve spare capacity.

`Json.stringify` escapes every lone surrogate as lowercase `\uXXXX`, so its JSON text is well-formed and parsing it restores the original code units. `Json.parse` preserves such escapes and joins an escaped high/low pair. See [JSON](/operations/json).

:::implementation
## Implementation details

### Level 1

Every engine observes UTF-16 code units. The [interpreter](../../packages/interpreter/src/strings.rs) works on units and JavaScript uses its built-in strings. Length, search results, indices, ordering and slice bounds count units. Indexing and slicing can produce a lone surrogate. Concatenation can join the halves of a pair again.

A `for` reads one code point at a time and advances the index by its width in units. Grapheme splitting is a separate operation. The interpreter uses Unicode segmentation and JavaScript uses `Intl.Segmenter`. The host Unicode data can change the treatment of newly introduced characters. Case conversion operates on well-formed runs and preserves unpaired units.

The [UTF-8 programs](../../conformance/level-1/bytes/utf8.fa) cover a byte order mark, malformed input, lone surrogates and byte offsets. Encoding replaces each unpaired unit with U+FFFD. `utf8Length()` counts the same bytes. Console output replaces unpaired units too. A capacity hint is evaluated once. The active engines report the current length as capacity.

### Margins

The parser removes the [margin](../../packages/parser/src/margin.rs) where it reads the text, so the syntax tree and every later stage hold the final one. Positions are those of the source. Only the first line of a text that lacks the margin is reported, because a closing quote too far to the right breaks the rule on all of them. The formatter asks the same module for the lines, and prints each one after the indentation of the line of code where the text begins.

### Native target

A string is an immutable [block of UTF-8](../../design/native-code.md#text) that its copies share. An isolated surrogate keeps the three bytes that UTF-8 would give it. Positions are byte offsets in an ASCII text. In another one, finding a position scans the text from its start, so an indexed loop over it takes quadratic time while a `for` stays linear. A slice that cuts a pair keeps the selected half, and two halves that meet become one character again.

The [storage decision](../../design/decisions.md#strings-utf-16-semantics-utf-8-storage) also plans inline short strings and a faster search of positions.
:::
