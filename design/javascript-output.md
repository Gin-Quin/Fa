# JavaScript output

The JavaScript generator turns the [intermediate representation](intermediate-representation.md) (IR) into the code a JavaScript developer would have written. It decides the shape of the text and nothing about the meaning of the program.

The crate is `fa-codegen-js` (`packages/codegen-js`). It depends on `fa-ir` only.

## 1. Principles

1. **The output is correct before it is pretty.** The direct translation of section 3 is complete on its own. The presentation of section 4 only rewrites it, and each rewrite says why it keeps the order of evaluation.
2. **The output reads like handwritten code.** Source names are kept, an expression is written as one expression, a `while` is a `while`.
3. **Use JavaScript values directly.** An `Int53` is a number, a string is a string, a function is a function. A module includes only the helpers it calls.
4. **What the generator cannot write correctly, it refuses.** `generate` gives an error that names the construct. It never writes code that may be wrong.

## 2. Three steps

| Step | Reads | Produces |
| --- | --- | --- |
| Translate | IR | A JavaScript tree: one statement per IR statement |
| Present | JavaScript tree | The same program with fewer names and the usual forms |
| Print | JavaScript tree | Text, with the parentheses the precedence needs |

Both styles start with validated IR and use the same translator, name allocation and printer. The direct style skips presentation. The translator and the presentation work on every core, by groups of functions. A single printer writes the program, because it numbers the pairs of types that it meets. The tree keeps operations such as a copy, a bound function or a module read distinct until the printer chooses their spelling.

## 3. Translation

### 3.1 Module

The generator writes one ECMAScript module for the whole program, including [imported files](../conformance/level-2/modules/entry.fa). It declares `const $modules = []` if the program has module values, then writes the functions in IR order, the entry statements and the helpers used by the program. The IR already contains the chosen function instances and the order of initialization.

An entry with a `return` or an incoming call or function reference stays a function. The module calls `$entry()` for a `Void` result or `process.exit($entry() & 255)` for an [integer status](../conformance/ir/level-2/arguments.ir). An async entry [runs as a task](#37-tasks). Other ordinary entries run at the top level. `arguments()` reads `process.argv.slice(2)`.

A test module checks the zero-based test index in `process.argv[2]` to invoke one test function with its own initializers. The selector belongs to the runner, so `arguments()` gives `[]` throughout a test module. Each invocation uses the same handler for escaping errors as an ordinary entry. An assertion reports its operand values in a template and gives `$stop` status 1 in a test module. Other stops keep status 101.

**The limits of the engine.** When the generator detects a possible [limit of the engine](intermediate-representation.md#33-stops), it installs a handler around the entry.

```js
try {
	console.log(deep(0));
} catch (error) {
	$limit(error);
}
```

The generator looks for a cycle of calls or function references and treats any indirect call as a possible cycle. A loop and an operation that can grow a string anywhere in the program also suffice. Some operations warrant a handler even on their own, including `filled_bytes`, string repetition and `BigInt` multiplication or exponentiation. The test can miss a repetition written out by hand. Thirty-one successive doublings by concatenation can still end in an uncaught `RangeError`.

`$limit` first checks `error instanceof RangeError`, then matches the entire message. It rethrows the original error for any other class or message.

| Host | Stack overflow | String length limit |
| --- | --- | --- |
| Bun 1.4.5 | `Maximum call stack size exceeded.` | `Out of memory` |
| Node.js 26.13.1 | `Maximum call stack size exceeded` | `Invalid string length` |

The messages `Maximum BigInt size exceeded` and `Out of memory: BigInt generated from this operation is too big` also report an out-of-memory stop.

Both stops write one line to standard error and exit with status 101. The handler can only report an exception the host throws. A process killed by the system cannot run it.

### 3.2 Names

| IR | JavaScript |
| --- | --- |
| `name` | `name` |
| `name.1` | `name$1` |
| `%0`, `%entry` | `$0`, `$entry` |
| A name that JavaScript reserves or refuses as a binding in strict code (`new`, `eval`, `arguments`, …), a global the output uses (`console`, `process`, `BigInt`, `String`, `Number`, `Array`, `Object`, `RangeError`) or should never hide (`undefined`, `NaN`, `Infinity`), `$modules`, a helper, or a local that has the name of a function of the program | The name followed by `$`, as many times as it takes to be free |

A module with tasks also reserves the names of [their runtime](#37-tasks) and the globals that it reads. A module with [observers](#38-observers) does the same.

No identifier of Fa contains `$`, so these names and the helpers never meet a source name. A local that has the name of a function is renamed because JavaScript hides the function in the whole block, the initializer of the local included.

### 3.3 Statements and values

| IR | JavaScript |
| --- | --- |
| `local x: T = value` | `const x = value;` or `let x = value;` when the function assigns `x` again |
| `local x: T` | `let x;` |
| `x = value` | `x = value;` |
| `expose count as module 0`, `module 0` | `$modules[0] = () => (count);`, `$modules[0]()` |
| `closure step()`, `closure step(n)` | `step`, `step.bind(undefined, n)` |
| `call @op(x)` | `op(x)` |
| `record(1, none)` for `{ x: Int53, label: String? }` | `{x: 1, label: undefined}` |
| `record(inner, name)` for `{ inner: …, name: String }` | `{inner, name}`: see below |
| `record(1, "one")` for the tuple `(Int53, String)` | `[1, "one"]` |
| `array(1, 2)`, `array()` | `[1, 2]`, `[]` |
| `length(items)`, `items[index]`, `users[0].name = "Ada"` | `items.length`, `items[index]`, `users[0].name = "Ada";` |
| `call array.push(items, value)` | `items.push(value);` |
| `call array.append(items, others)` | `for (const item of others) items.push(item);`, because `items.push(...others)` overflows the stack on a long list |
| `call array.insert(items, index, value)` | `items.splice(index, 0, value);` |
| `call array.delete(items, index)` | `items.splice(index, 1);` |
| `call array.take(items, index)` | `items.splice(index, 1)[0]` |
| `call array.pop(items)` | `items.pop()` |
| `call array.reverse(items)`, `call array.sort(items)` | `items.reverse()`, `items.sort(comparator)` for [numeric values](../packages/codegen-js/tests/programs/array-reordering.js) |
| `array(pair)` for a map, `array(x)` for a set | `$table([pair], true)`, `$table([x], false)` |
| `key_index(scores, key)` | `$keyIndex(scores, key)` |
| `call table.put(scores, pair)` | `$tablePut(scores, pair)` |
| `call table.take(scores, i)` | `scores.splice(i, 1)[0]` |
| `to_bytes(items)`, `bytes_to_array(data)` | `Uint8Array.from(items)`, `Array.from(data)` |
| `filled_bytes(length, value)` | `$filledBytes(length, value)` |
| `encode_utf8(text)`, `decode_utf8(data)`, `decode_utf8_lossy(data)` | `$encodeUtf8(text)`, `$decodeUtf8(data)`, `$decodeUtf8Lossy(data)` |
| `slice(items, start, end)` | `items.slice(start, end)`, followed by the item copy when needed |
| A store of an array read from a place | `items` when shared, `[...items]` for a flat copy or `items.map(item => ({...item}))` for flat object items |
| `tag(Shape.Circle, %0)` with object data | `{$t: 0, radius: 1.5}` for a folded literal, `{$t: 0, ...data}` for a shared object named `data` |
| `tag(Shape.Labelled, "north")`, `tag(Shape.Point)` | `{$t: 1, value: "north"}`, `{$t: 2}` |
| `shape[Shape.Circle].radius`, `shape[Shape.Labelled]` | `shape.radius`, `shape.value` |
| `item[A.Left\|B.Right].count` | `item.count` on the inline record payload |
| A store of `shape[Shape.Circle]` | `{radius: shape.radius}` |
| `line.start.x`, `point.x = 2` | `line.start.x`, `point.x = 2;` |
| `pair[0]`, `line.ends[1].x = 2` | `pair[0]`, `line.ends[1].x = 2;` |
| A store of a record read from a place | `point` where no change can be seen (see below), otherwise `{...point}`, `{...line, start: {...line.start}}`, or `point && {...point}` when both sides can be `none` |
| A store of a wider object in `{ name: String }` | `const human = superHuman;` when shared, `const human = {name: superHuman.name};` when copied |
| A store of a tuple read from a place | `pair` where no change can be seen, otherwise `[...pair]`, every item listed when the item types change or one is a record or a tuple (`[entry[0], {...entry[1]}]`), or `pair && [...pair]` when both sides can be `none` |
| A record argument, a record result read from a place | `show(point);`, `return point;`, or `return {...point};` for a parameter of the same type. A wider argument also passes directly. Returning a wider parameter can give `return {name: user.name};` |
| `call f(a, b)` | `f(a, b);` |
| `if c { … } else { … }` | `if (c) { … } else { … }` |
| `loop @0 { … }` | `while (true) { … }` |
| `break @0`, `continue @0` | `break;`, `continue;` when the label is the innermost loop. Otherwise the loop is labeled `loop0:` and the statement names it. |
| `return x` | `return x;` |
| `stop "assertion failed" at 5:3` | `$stop("assertion failed", "main.fa:5:3");` |
| `throw x` | `throw new $Failure(x);`: see [failures](#36-failures) |
| `do { … } catch error: T { … }` | `try { … } catch ($caught) { … }`: see [failures](#36-failures) |
| `call load(id)` of an async function | `yield* load(id)`: see [tasks](#37-tasks) |
| `start load(id)` | `$start(load, [id])`, or `$detach(load, [id])` without a handle |
| `block load(id)`, `block time.sleep(ms)` | `$block(load(id))`, `$pause(ms)` |
| `observer()`, `source()` | `new $Observer()`, `$source()`: see [observers](#38-observers) |
| `source(%people)`, `copy(%people)`, `source(%people, items, item(0))` | `$people`, `$people`, `$part($people, "$items", 0)` |
| `source_among(%first, %second)` | `$among($first, $second)` |
| `read(%count)`, `change(%people, items, item(i), "name")` | `$read($count);`, `$change($people, "$items", i, "name");` |
| `call observer.watch(log, %1)`, `call observer.derive(double.observer, %2)` | `$watch(log, () => show(count, $count));`, `$derive(double.observer, () => compute(…));` |
| `call observer.refresh(double.observer)`, `call observer.end(log)` | `$refresh(double.observer);`, `$dispose(log);` |
| `add`, `subtract` without check | `a + b`, `a - b` |
| Integer `multiply` without check | `a * b + 0` |
| Integer `negate` without check | `0 - a` |
| Float `multiply`, `divide`, `negate` | `a * b`, `a / b`, `-a` |
| [Bits and shifts](../packages/codegen-js/tests/programs/bits.js) through 32 bits | `&`, `\|`, `^`, `~`, `<<`, `>>` or `>>>`. A mask selects the low unsigned bits and paired shifts extend the sign of a small signed word. |
| Bits and shifts from 64 bits | The same operations on BigInts. The unsigned right shift uses `>>` on a nonnegative value. `BigInt.asIntN` or `BigInt.asUintN` keeps the receiver's width. An `Int53` result uses a signed 64-bit word and checks the JavaScript bound before conversion to a number. |
| Float `floor_divide`, `floor_remainder`, `power` | `$floorDivide(a, b)`, `$floorRemainder(a, b)`, `Math.pow(a, b)` |
| `parse_integer(text)`, `parse_float(text)` | [The helpers](../packages/codegen-js/tests/programs/parse-numbers.js) check the entire [decimal grammar](intermediate-representation.md#25-values) before calling `BigInt` or `Number`. Invalid text gives `undefined`. |
| `to_float` | `Number(a)` for a wide integer or a `BigInt`, otherwise `a` |
| `to_percentage` | `a / 100`, converting a wide integer to a number before division |
| `floor`, `ceiling`, `truncate`, `round`, `square_root`, `absolute`, `is_nan`, `is_finite` | `Math.floor(a)`, `Math.ceil(a)`, `Math.trunc(a)`, `$round(a)`, `Math.sqrt(a)`, `Math.abs(a)`, `Number.isNaN(a)`, `Number.isFinite(a)` |
| An operation other than `negate` and the exact float functions whose destination is a `Float32` | The same expression inside `Math.fround(…)`: `Math.fround(single * 2.0)`, `Math.fround(count)` for `to_float` |
| `local color: Enum { red, green } = 1` | `const color = 1;` |
| `is(value, Enum { red, green })` | `typeof value === "number"` |
| `none`, a union value | `undefined`, the value itself |
| `is(value, String)`, `is(value, Int53)`, `is(value, Boolean)` | `typeof value === "string"`, `typeof value === "number"`, `typeof value === "boolean"` |
| `is(value, BigInt)`, `is(value, UInt64)` | `typeof value === "bigint"` |
| `is(value, None)` | `value === undefined` |
| `is` on an array, tuple or object | `typeof value === "object"` when no other alternative has object representation. See [unions](#unions) and [tagged types](#tagged-types) |
| `is(shape, Shape.Point)` | `shape.$t === 2` or `shape?.$t === 2` when `none` is possible |
| `is(shape, { radius: Float64 })` beside tagged members and `None` | `typeof shape === "object" && shape.$t === undefined` |
| Copy of a union with an object and a string | `typeof value === "object" ? {...value} : value` |
| Equality of unions with an object and a string | `typeof a === "object" ? typeof b === "object" && a.x === b.x : a === b` |
| Float constant | The IR spelling, including `-0.0`, `NaN`, `Infinity` and `-Infinity` |
| `to_integer(value)` after a successful range test | `value + 0` to normalize negative zero or `BigInt(value)` for a wide destination |
| `add`, `subtract`, `multiply`, `negate` with `or stop` | `$add(a, b, "Integer", "main.fa:5:6")`, with the bounds appended for a narrower destination, and likewise `$subtract`, `$multiply`, `$negate` |
| `equal`, `not_equal` on scalars or against `none` | `a === b`, `a !== b`, so `equal(x, none)` is `x === undefined` |
| `equal(superHuman, human)` for `human: { name: String }` | `human.name === superHuman.name` |
| `equal`, `not_equal` on records | `a.x === b.x && a.y === b.y`, `a.x !== b.x \|\| a.y !== b.y`, and `a[0] === b[0] && a[1] === b[1]` on tuples |
| `equal(a, b)` on arrays of integers | `a.length === b.length && a.every((item, index) => item === b[index])` |
| `not_equal(a, b)` on arrays of integers | `a.length !== b.length \|\| a.some((item, index) => item !== b[index])` |
| `less`, `less_or_equal`, `greater`, `greater_or_equal` | `a < b`, `a <= b`, `a > b`, `a >= b` |
| `not` | `!a` |
| `concatenate` | `a + b` |
| `length(text)` | `text.length`, `"héllo".length`, `(a + b).length` |
| `unit_at(text, index)` | `text[index]` |
| `code_unit_at(text, index)` | `text.charCodeAt(index)` |
| `code_point_at(text, index)` | `String.fromCodePoint(text.codePointAt(index))` |
| `includes(text, search)`, `starts_with(text, prefix)`, `ends_with(text, suffix)` | `text.includes(search)`, `text.startsWith(prefix)`, `text.endsWith(suffix)` |
| `index_of(text, search)`, `last_index_of(text, search)` | [Search for the UTF-16 position](../packages/codegen-js/tests/programs/string-search.js) and map a missing result to `undefined` |
| `upper_case(text)`, `trim_start(text)`, `repeat(text, n)` | `text.toUpperCase()`, `text.trimStart()`, `text.repeat(n)` |
| `to_text` or a console argument on an enumeration | `["red", "green"][color]` or `{0: "pending", 1: "active", 9: "archived"}[status]` |
| `to_text` on other scalars and scalar unions | `String(a)`, or `a` for a string. A possible `none` first gives `a ?? "none"` |
| `to_text` or a console argument on an array | `` `[${items.join(", ")}]` `` for integers, `` `[${names.map(item => $quote(item)).join(", ")}]` `` for strings |
| `to_text` or a console argument on a record | `` `{ x = ${point.x}, y = ${point.y} }` `` or `"{}"`, and `` `(${pair[0]}, ${$quote(pair[1])})` `` for a tuple |
| `to_text` or a console argument on a tagged value | `` `Shape.Circle { radius = ${circle.radius} }` ``, `` `Shape.Labelled(${$quote(label.value)})` `` or `"Shape.Point"` |
| `console.log`, `console.error` | `console.log(a, b)`, `console.error(a, b)`, or one template: see below |
| An integer, a Boolean, a string constant | `42`, `-7`, `true`, `"text"` with the escapes of JavaScript. A null character before a digit is `\x00`, because strict code reads `\01` as an octal escape. |

**A [module read](../conformance/ir/level-2/module-values.ir) calls a getter.** `expose` installs it at the position of the module value. Each invocation reads the entry local again and copies the result according to its declared type. Subsequent assignments are visible to later reads. Earlier results keep their values.

**A [closure](../conformance/ir/level-2/closures.ir) binds the leading parameters.** The generator converts captures to the parameter types and copies aggregates at creation. With no captures the function itself suffices. A closure that [borrows a place](../conformance/ir/level-3/captured-values.ir) for reading reads it at each call, and its other captures once, as in `((captured0) => (...args) => show(items, captured0, ...args))(count)`. An indirect call converts arguments according to the local's function type and uses the ordinary [failure handler](#36-failures). A function alternative tests `typeof value === "function"`.

[Common methods](../conformance/level-2/methods/common.fa) use the branches and ordinary calls of the IR. A [guarded call](../conformance/level-2/methods/safe-access.fa) evaluates its arguments only in the branch that calls the method. [Callback loops](../conformance/level-2/array-callbacks.fa) retain the IR order of reads, writes and calls, including the point where a failure ends the loop.

**A named union member carries its tag.** The generator collects full tags from every function result and local type, including parameters and nested types. Sorted distinct names receive integers starting at zero. The [examples above](#33-statements-and-values) assume only the three `Shape` members occur.

The property `$t` cannot collide with a source field. A member with object data has the object's fields beside `$t`. A member without data has only `$t`. Every other data type occupies `value`, including a tuple, a nested member and a union that can hold an object. A store between the two forms, such as `A.Y({ name: Int53 })` into `A.Y(Int53 | { name: Int53 })`, [makes a new object](../conformance/ir/level-1/tagged-widening.ir).

A tagged alternative tests its number. Optional chaining protects the read on `undefined`. A scalar's `$t` is `undefined`, so it never matches a number. When a union contains tagged alternatives, an ordinary object requires an absent tag. A possible scalar or `None` adds a preceding `typeof` test. A possible tuple adds `!Array.isArray(value)`, and the tuple itself uses `Array.isArray(value)`.

**An array has the same kind as a tuple.** All tuple tests above also apply to arrays. A proven index uses brackets directly on either side of an assignment. The presentation counts the index local as a read in both places.

**[Sets and maps](../conformance/ir/level-2/table-update.ir) keep insertion order in arrays.** The `$map` property is `false` for a set of items and `true` for a map of pairs. A [union](../conformance/ir/level-2/table-union.ir) distinguishes these from plain arrays and tuples by the marker, absent on both. The steps `[as:set]`, `[as:map]` and `[as:array]` add nothing to the printed path. A table copy applies the usual array copy to the items and restores the marker with `Object.assign`.

`$table` inserts each item with `$tablePut`. A duplicate leaves a set unchanged or replaces the pair at its existing position in a map. Only a new key returns `true`. [Lookup](../conformance/ir/level-2/table-lookup.ir) returns `-1` for absence.

**[A long table](../conformance/level-2/tables/long-tables.fa) has an index**, made by the first search among 16 entries or more. `$index` is a JavaScript `Map` from each key to a number, given in the order of insertion. A removal shifts the entries, so an entry is at its number or before it, by at most the count of removed entries. Their order never changes, so a search by halves finds the position between these bounds. Without a removal, both bounds are equal.

- The generated code still removes an entry with `splice` alone. A removed key keeps its number, which leads to no entry. The index is made again when more than half of its keys are removed.
- A copy starts without an index, and makes its own when something looks for a key.
- A record, a tuple or a collection used as a key is compared by its fields, one entry after the other. So are the keys of a table with `$same`. Building and comparing such tables takes quadratic time.

`$tableEqual` compares tables independently of insertion order. It uses SameValueZero recursively for keys, so both zeros agree and `NaN` matches itself. Ordinary map values keep IEEE comparison unless the entire map is part of a key. A shared object can have more fields than its type, so the stored keys and both sides of a comparison are [exact copies](../conformance/level-2/tables/hidden-fields.fa). The searched key can stay shared, since only the fields of the stored key are read. [Private fields](../conformance/ir/level-2/private-field.ir) retain their `#` prefix in storage and copies. Equality and printing omit them.

The integers `5` and `5n` are equal in `Integer | Int64` and differ in `Float | Int64`, which `$tableEqual` cannot know. A table whose key or value holds an integer with [both representations](../conformance/ir/level-3/two-integer-kinds.ir) carries a function `$same`, which compares its items by their types with a case of `$treeSame`.

**A tuple is an array**, since the IR writes it as a record whose fields are named by their positions (`fa_ir::is_tuple`): the literal lists the items in order, a step is the [path of the IR](intermediate-representation.md#24-operands-and-constants) `pair[0]`, and every rule below on records holds for tuples as it is.

**A record literal lists every field in order.** An absent optional field stays in the object with the value `undefined`. A computed key `["__proto__"]` defines an ordinary field where a bare key would set the prototype. Assigning a field alone leaves the local binding `const`.

**A field named as the local that fills it is written once**, by the printer in both styles: `{inner, name}` for `{inner: inner, name: name}`. JavaScript reads the shorthand `{name}` as `{name: name}`, so the rule is only a matter of text. It applies when the value is the read of a whole local whose JavaScript name is the name of the field: never a copy, a path or a constant, and never the field `__proto__`, which keeps its computed key. A local renamed with `$` never matches, since no field name holds a `$`.

**A record is shared where no change can be seen.** A JavaScript object or array is shared, a record of the IR is a value, so a store of a record read from a place copies it, except where nobody can see the difference. Before it translates a function, the generator reads two properties of each local from the whole function, whatever the order of the statements: a local is **changed** when a field or array item below it is assigned somewhere or a call changes an array rooted at it, and **returned** when a `return` gives a place rooted at it. A store of a record read from a place (a declaration or an assignment of a local, a store into a field, an operand of `record`, `array` or `tag`, a `return`) then shares or copies:

```rust
match receiver {
	// A store into a local, or into one of its fields, or an operand of `record`, `array` or `tag` for it.
	Receiver::Local(local) => !changed[local] && !returned[local] && !changed[source],
	Receiver::Caller => !is_parameter(source),
}
```

- A store into a local that is neither changed nor returned, read from a place whose local is not changed, shares: `const start = line.start;`.
- A `return` of a place whose local is not a parameter shares: `return point;`.
- Every other store copies: into a changed local, from a changed local, into a returned local, and a `return` of a place rooted at a parameter. A store into a field always copies, since it makes its local a changed one.

**Sharing and ownership.** A borrowed parameter gives read-only access. A store from that parameter follows the ordinary sharing rule. An [owned parameter](../conformance/ir/level-3/owned-argument.ir) receives an independent value and may change it. An explicit `copy` materializes independent mutable storage. A `move` transfers the existing value. The translator treats moved locals, aliases and their owners as potentially changed when considering other stores.

**Local references.** The printer substitutes the [direct path](../packages/codegen-js/tests/programs/borrowed-places.js) at each use. A dynamic index is captured once. A [reborrow](../packages/codegen-js/tests/programs/reborrow.js) changes the saved indices of just that binding. An [optional reference](../packages/codegen-js/tests/programs/optional-place.js) remembers presence separately from the value in the slot. The checker has established presence before a write, so the destination stays a direct assignment. Presentation keeps the bindings needed by the path.

**References returned by a call.** A [selection](../packages/codegen-js/tests/programs/selection.js) is the array of keys below its owner, or `undefined` when it designates nothing. `$parent` follows all keys but the last, so each use of the reference stays an ordinary assignable access. A table key is found again at each use because a row can move. Pushing or replacing an inline object above the item therefore needs no update of the reference.

**Views.** `$view` returns a slice of a string, a `subarray` of bytes, and a proxy of an array that forwards its items. The checker has already excluded a change of length.

**Loans.** A `mut` parameter that receives a whole local, or a `followed` one that receives a number, gets an [accessor object](../packages/codegen-js/tests/programs/mutable-capture.js) with a `value` that reads and writes this local. A field or an item passes an accessor of its place in the same way. An array or an object that the callee only changes inside passes directly. An empty array stored in a lent place empties [the array that it holds](../conformance/level-3/effects/variadic-clear.fa), because the caller of a variadic function knows this array. A function that [moved an array out of the same parameter](../conformance/level-3/moves/replaced-field.fa) stores a new one instead. When the parameter reads a number in another representation, the accessor gives a [view](../conformance/ir/level-3/wider-places.ir) of the place: each field, tuple item or datum of a member converts on a read and changes its original on a write. A part without such a number is the original itself. The [items of a variadic argument](../conformance/ir/level-3/variadic-views.ir) are views in the same way. A [followed parameter](../packages/codegen-js/tests/programs/followed-parameters.js) that only reads receives an accessor without `set`. An exposed module value has one accessor in `$modules`. `$forward` calls a function whose callback can throw errors that the function does not declare. It marks them so that handlers in between let them pass.

**Destruction.** Only a local with a registration or a `drop_if_live` needs a [liveness flag](../packages/codegen-js/tests/programs/conditional-cleanup.js). A move clears the flag before entering a call that might throw. A successful store sets it after the right side completes. A drop calls the named destructor if supplied, releases the value and clears the flag. The [registrations of a block](../packages/codegen-js/tests/programs/defer.js) share one `try … finally`. A counter tells which were reached when there are several. A destructor of a recursive type takes a [list of pending children](../packages/codegen-js/tests/programs/children.js), which `$drain` empties in a loop.

**A copy follows the receiver's type.** With the same record fields and types in the same order, a spread copies the scalar fields. With different record types the copy lists the receiver's fields by name in its order. Each nested record follows the same rule, as in `{start: {x: line.start.x}, end: {...line.end}}`. The [sharing rule](#record-sharing) also applies across types. Paths, comparisons and printed text use only the fields of the declared type, so the extra fields of a shared value stay invisible.

**An array follows the same sharing rule.** When copying, a spread suffices if no item needs a copy. Otherwise `map` applies the usual store to each item, including nested copies, kind tests and field selection by name. A folded literal copies its operands for their final receiver. A parameter can borrow an array. A returned parameter needs a copy.

**Changing an array writes through its place.** The first argument of each [array call](intermediate-representation.md#26-statements) is the receiver. The value in `push` or `insert` is a store into that changed local, so it takes the usual item copy. An item removed by `take` or `pop` belongs to the receiver of the result. A slice already has its own outer array. When the sharing rule asks for a copy, only its items need the usual `map`, as in `points.slice(start, end).map(item => ({...item}))`.

**A union copy follows the kinds that can cross the store.** A scalar passes through. Each record takes its usual copy under a kind test. When only a record and `None` can cross, `point && {...point}` preserves absence. When only the record can cross, the copy is `{...point}`. This applies recursively. The kinds that take the same copy share its text, and the most frequent one comes last, without a test: `shape.$t === 2 ? {...shape, value: [...shape.value]} : {...shape}`.

**A long copy or equality is a [function](../packages/codegen-js/tests/programs/large-types.js) of the program**, one for each pair of types: `$copy3(shape)`, `$equal1(left, right)`. It is long when it names more than 12 parts, which are the alternatives and the fields of both types at any depth. A copy that can use a spread only names the fields that hold a record. So the choice depends on the types alone, never on the place that is read.

- The function calls those of the large types inside it, and the place that it receives is read once.
- An [exact copy](../conformance/level-3/large-types/hidden-fields.fa) and an equality of keys have their own functions.
- The function of a type that [holds recursive values](../conformance/level-3/large-types/recursive-parts.fa) gives them to its last parameter, `$child`. This is the helper below, or the loop of this helper when the function of a node makes the call.
- The data of a member, copied out of its object, lists its fields where it is used, because its type does not tell that the object also holds a tag.

**A recursive value is copied node by node.** The generated `$treeNode(pair, value, child)` copies one node, with one case for each pair of recursive types that the program converts. `$treeCopy` lists the nodes, then copies the children before their parents, so the depth of a value never uses the stack. `$treeEqual` compares two nodes with the types of their pair, then their children. The entries of a table are copied whole, because the search of a key needs a complete answer. A [writable view with wider numbers](../conformance/level-3/recursive/number-views.fa) uses `$treeView`, where reading a child makes its view.

**A tagged value follows the same sharing and copy rules.** A copy retains `$t` and copies nested records, as in `{...mark, center: {...mark.center}}`. A step to inline object data adds nothing to the path, so an assignment through it writes the field directly. When a store or argument reads that object whole, the generator makes a literal from its declared fields. This also applies to a return and to the operand of `record` or `tag`. Spreading the member or passing it directly would let a later `is` observe the old tag. A [loan of this object](../conformance/ir/level-3/member-data.ir) gives a view without the tag, also through a reference. Nested fields still follow the receiver's copy rule.

**Array equality checks length first.** Equal lengths let `every` compare the items in order. Inequality uses `some` with the opposite comparison. Each callback uses the same item comparison as a field, including for nested arrays, records and NaN.

**A record comparison reads each field of the accepting type in place.** The two paths use the same name even if the positions differ. Nested fields give paths such as `a.start.x`. An empty record contributes no test, so equality of two empty records gives `true` and inequality gives `false`. A union guards field reads by kind and compares scalars with `===` or `!==`. These tests compare two optional records with one field.

```js
const same = a === undefined ? b === undefined : b !== undefined && a.x === b.x;
const different = a === undefined ? b !== undefined : b === undefined || a.x !== b.x;
```

**A tagged value prints its full name.** Object data follows a space. Other data goes between parentheses with the quoting of a record field. When the data itself is a union the held alternative selects the punctuation. The console and `to_text` use the same template, including when a member occurs inside a tuple or object.

**An array prints inside brackets.** A plain number or Boolean uses `join(", ")` directly. Other items first go through `map` with the printed form of a field, including quotes around strings and `"none"` for absence. The resulting template joins surrounding text like any record template.

**A record prints as one template.** It lists the fields of the operand type in order. Nested records contribute their parts directly. An optional record needs a branch, as in `` point === undefined ? "none" : `{ x = ${point.x} }` ``. A string field uses `$quote(item.name)` and an optional string field uses `item.label === undefined ? "none" : $quote(item.label)`. Other optional fields use `?? "none"`.

A program that prints a string field includes `$quote`. It escapes exactly the six characters of the [printed form](intermediate-representation.md#25-values). The replacement runs once on the original text so the backslashes it adds survive.

```js
function $quote(text) {
	const escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"};
	return `"${text.replace(/[\\"\n\r\t\0]/g, character => escapes[character])}"`;
}
```

**An integer is never `-0`.** An integer product, floor quotient or remainder loses its negative zero with `+ 0`. Integer negation uses `0 - a`.

**A float keeps its sign of zero.** Float arithmetic and comparisons use the JavaScript operators directly. A negative operand of unary minus takes parentheses, as in `-(-0.0)`.

**A float floor quotient comes from the remainder.** `$floorDivide` runs the same binary64 operations as the interpreter ([float arithmetic](intermediate-representation.md#25-values)), so every engine gives the same bits. `$floorRemainder` serves both kinds as it is, since it already adds zero to a zero remainder. The integer quotient keeps its inline `Math.floor(a / b) + 0`, which is exact for integers and wrong for floats: `1.0 / 0.1` rounds up to `10`, while `0.1` goes 9 times into `1.0`.

```js
function $floorDivide(left, right) {
	const remainder = left % right;
	let quotient = (left - remainder) / right;
	if (remainder !== 0 && (remainder < 0) !== (right < 0)) {
		quotient -= 1;
	}
	const floor = Math.floor(quotient);
	return quotient - floor > 0.5 ? floor + 1 : floor;
}
```

**A float power is `Math.pow(a, b)`**, chosen over the operator `**`, which JavaScript refuses after a unary minus. Its rounding is the engine's: see [float arithmetic](intermediate-representation.md#25-values).

**A function of one float is the function of JavaScript**, one table in the printer: `Math.floor`, `Math.ceil`, `Math.trunc`, `Math.sqrt`, `Math.abs`, `Number.isNaN` and `Number.isFinite`, each exact or correctly rounded as the IR asks. Only `round` needs a helper, since `Math.round` rounds a half up (`Math.round(-2.5)` is `-2`) where the IR rounds it away from zero. A negative value is rounded as its opposite, which keeps the sign of a zero (`-0.2` and `-0.0` give `-0`) and lets NaN through:

```js
function $round(value) {
	return value < 0 ? -Math.round(-value) : Math.round(value);
}
```

Only the square root of a `Float32` takes `Math.fround(…)`: every other result is already a value of its operand's type.

**Strings compare like in the IR.** `<` on two JavaScript strings compares UTF-16 code units.

**A string is a JavaScript string**, a sequence of UTF-16 code units as in the [IR](intermediate-representation.md#strings), so `length`, the reads at an index and a lone surrogate need nothing of their own. The index is proven, so a read writes no test. The text of a read is any expression, as the receiver of `.length` is: a temporary folds into it, `(first + second)[1]`.

**An output writes U+FFFD for a lone surrogate** without a helper: Bun 1.4.5 and Node 26.13.1 write `EF BF BD` for it on both consoles, alone and inside a longer text, as the IR asks.

**A console call writes its texts as they are.** JavaScript reads the directives `%s`, `%d` and the others in a string argument that other arguments follow: Node in the first argument, Bun in any of them. A record containing a string at any depth can also hold a `%`. So when a text that may hold a `%` is followed by another argument, the call takes one argument instead, a template that joins the arguments with one space: `` console.log(`${text} ${count}`) ``. A single argument is never read so, and the other calls keep their arguments. A call with more than 255 arguments takes one template too: Bun drops the arguments after the 255th without a word.

**A float console argument uses `String(value)`.** This gives [the printed form of the IR](intermediate-representation.md#25-values), including `0` for `-0.0`. A joined template already makes this conversion.

**A percentage prints with [`$percentageText(value)`](../packages/codegen-js/tests/programs/percentages.js)** in the same places as a `Float32`. The helper appends `%` to `String(Number((value * 100).toPrecision(15)))`. The conversion to a number removes trailing zeros.

**A `Float32` prints with `$float32Text(value)`**, everywhere a value prints: `to_text`, a console argument, a field, an item. It is chosen like the lookup of an enumeration: `typeof value === "number" ? $float32Text(value) : value` beside a string, `value === undefined ? "none" : $float32Text(value)` for an optional. `toPrecision` rounds the exact value, ties away from zero, and 9 digits always read back, so the loop ends with the shortest rounding that gives the same `Float32`, and `NaN` at 9.

```js
function $float32Text(value) {
	let digits = 1;
	while (digits < 9 && Math.fround(Number(value.toPrecision(digits))) !== value) {
		digits += 1;
	}
	return String(Number(value.toPrecision(digits)));
}
```

**An enumeration prints by looking up its name.** The names form an array when the values are their positions, otherwise an object keyed by value. The same lookup appears in a template, including a record or tuple, as in `` `{ color = ${["red", "green"][item.color]} }` ``. An optional gives `color === undefined ? "none" : ["red", "green"][color]`. Beside a string, `typeof value === "number" ? ["red", "green"][value] : value` keeps a string like `"1"` out of the lookup.

**A scalar union of integers, floats, Booleans or strings with `None` outside a record uses `x ?? "none"`** in `to_text`, a console argument or a template, before the conversion its inner type needs. So `to_text` of an `Int53?` is `String(x ?? "none")`, a console argument of a `Float64?` is `String(x ?? "none")`, the one of a `String?` is `x ?? "none"`, and a part of a template is `${x ?? "none"}`. The constant `none` is the text `"none"` there. The rule that joins console arguments counts an optional string as a string. JavaScript refuses `??` beside `&&` or `||` without parentheses, so the printer ranks `??` below `||`: each one is in parentheses inside the other.

**The console is the console of the host.** On a terminal, Bun and Node color the numbers and the Booleans that `console.log` receives, and what `console.error` writes. This is the presentation of the host, not a part of the program: the text of a program is what a pipe receives, and the tests run without colors.

**`else { if … }` is written `else if`** by the printer, in both styles: the block holds one statement and declares nothing.

### 3.4 Checks and stops

A `stop` statement calls `$stop` with the reason as written and the source location. Like a `return`, it ends its block. The call can stand at the top level. For checks and stops the translator takes the file from the [location](../conformance/ir/level-2/location.ir) when present and from the IR function otherwise. Presentation preserves the file, line and column when it folds a check into an expression.

```js
function $stop(reason, place) {
	console.error(`stop: ${reason}\n  at ${place}`);
	process.exit(101);
}
```

In a module with both a `stop` statement and checked arithmetic, `$overflow` gives the same helper the reason for the stop.

```js
function $overflow(exact, type, place) {
	$stop(`integer overflow: ${exact} doesn't fit in ${type}`, place);
}
```

When only arithmetic can stop the program at a source location, the printer puts the body of `$stop` directly in `$overflow`.

An operation without an overflow suffix has a proof from the checker. The interpreter verifies the result. A module with rounded arithmetic also protects the operand assumptions of that proof.

An operation with `or stop` checks the inclusive range of the place receiving the result, on declaration or assignment. The type name on the operation is for the message alone. For example, an addition into `Integer<0, 200>` can say `or stop "Score"`. The call is `$add(score, step, "Score", "main.fa:5:6", 0, 200)`.

The helper computes with numbers. Every integer in the destination range is exact, and rounding a result outside the safe integers cannot bring it back inside. On failure the helper recomputes the exact result with `BigInt` for the [two lines of the stop](intermediate-representation.md#33-stops). The program exits with status 101.

An arithmetic helper has two forms. Here all checked additions go to `Int53` and the module has no `stop` statement.

```js
function $add(left, right, type, place) {
	const result = left + right;
	if (!Number.isSafeInteger(result)) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}

function $overflow(exact, type, place) {
	console.error(`stop: integer overflow: ${exact} doesn't fit in ${type}\n  at ${place}`);
	process.exit(101);
}
```

When at least one checked addition goes to a narrower range, the helper takes two more numbers, which default to the bounds of `Int53` for the calls that pass none.

```js
function $add(left, right, type, place, minimum = Number.MIN_SAFE_INTEGER, maximum = Number.MAX_SAFE_INTEGER) {
	const result = left + right;
	if (result < minimum || result > maximum) {
		$overflow(BigInt(left) + BigInt(right), type, place);
	}
	return result;
}
```

The printer makes this choice separately for each operation. A program that only uses narrow ranges carries two default values it never uses. A third form without them would follow a second rule and need its own tests: one rule and one form less to test are worth more.

Decided by Fable on 2026-12-20.

### 3.5 Wide and release integers

Explicit 64- and 128-bit integers use JavaScript `BigInt`. A literal gets the appropriate spelling at its destination. Mixed operations convert the number operand to a `BigInt`. A store, argument or result that changes representation uses `Number` or `BigInt`, also when projecting a field in a record or array. The generator refuses native `Integer` ranges and enumeration members outside `Int53`. A wide constant can occur directly in the IR.

[Fa `BigInt`](../packages/codegen-js/tests/programs/arbitrary-integers.js) uses the same representation. Its literals keep all digits and its arithmetic has no overflow check. The quotient and remainder helpers implement floor division for negative operands. The module catches a host limit on the size of a multiplication or power as an out-of-memory stop. A conversion from a rounded `Integer` to an exact representation first verifies the safe bound on which later proofs depend.

`or wrap` uses [modular arithmetic](intermediate-representation.md#25-values). For a destination held in a number, the helpers of `+`, `-` and `*` first compute with numbers: a rounded result can't come back inside the range, so one that is inside is exact. Outside, they compute again with `BigInt`, which keeps the low bits of a product. `$wrapPower` reduces after each multiplication, so even a `UInt128` exponent needs at most 128 squarings. Only the final result converts back to a number for narrow destinations.

[`or saturate` and `or none`](../packages/codegen-js/tests/programs/integer-policies.js) compute in `BigInt` and compare against both endpoints. A narrow `or none` uses `$toNumber` to keep `undefined` intact when no integer fits. `$boundedPower` limits the exponent while preserving its parity. A result beyond every supported width selects the same endpoint or missing value as the full power.

`or round` uses binary64 arithmetic. The helper `$integer` allows finite results beyond the safe interval, checking bounds when a subsequent store or proof requires them. The generator adds these guards only in modules that can produce rounded integers. See the examples that [round](../packages/codegen-js/tests/programs/rounded-arithmetic.js) and that [wrap](../packages/codegen-js/tests/programs/release-arithmetic.js).

### 3.6 Failures

An error travels as an exception. One constructor of the runtime holds the value: it does not extend `Error`, so a failure captures no stack. A module that throws or catches a failure writes it once, after the helpers. It is a function declaration and not a `class`: a function declaration exists before the first statement of the module runs, as every helper must, and a class declared below the code that throws would not exist yet (Node answers `ReferenceError`, though Bun accepts it).

```js
function $Failure(value) {
	this.value = value;
}
```

`throw x` is `throw new $Failure(x);`. The error is stored as a `return` stores its result: into the `error` of the innermost handler, or into the caller, so the [sharing rule](#record-sharing) decides whether a record read from a place is copied, and a local thrown counts as returned. A call that fails needs nothing: the exception leaves it.

`do … catch` is a `try` whose handler first throws again everything that is not a failure (a stop, a limit of the host, an error of the host), then declares `error` from the payload. This is the direct translation. The [presentation](#4-presentation) drops an unread binding.

```js
try {
	value = parse(text);
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const error = $caught.value;
	value = 0;
}
```

`return`, `break` and `continue` cross a `try` as the IR says. `$Failure` and `$caught` are taken as the helpers are: a local named so takes a `$` more. An inner handler declares its own `$caught`, which hides the outer one only after the outer one was read.

**The entry may fail.** Its statements, or the call `$entry()`, go in a handler that writes `error: ` and the text of the error to the standard error, then exits with the status 1:

```js
try {
	console.log("before");
	save();
} catch ($caught) {
	if (!($caught instanceof $Failure)) {
		throw $caught;
	}
	const $error = $caught.value;
	console.error(`error: ${$error}`);
	process.exit(1);
}
```

The text is the [printed form](#33-statements-and-values) of the error type of the entry, so the handler needs a place of that type: the generator gives the entry one more local, `%error` (`$error`), before it translates. A program that can reach a [limit of the engine](#31-module) keeps its `try` around this one.

### 3.7 Tasks

The [turns and the cancellation](intermediate-representation.md#35-tasks) are those of the IR. The runtime is in [tasks.rs](../packages/codegen-js/src/tasks.rs), and a module holds only the parts that it calls.

**An async function is a generator function**, and a call that waits is a `yield*`. The value of a `yield` means nothing: before it, the task has joined a queue or told the tasks it waits for how to wake it.

```js
function* main() {
	const task = $start(load, [1]);
	yield* $wait(task);
	console.log($result(task));
}

$run(main);
```

**`$start` receives the function and its arguments apart.** The arguments are evaluated at the start, and the function is called at the first turn, async or not. A function whose body opens with registrations of its parameters owns these arguments: `$start` then also receives the function that destroys them, for a [cancellation before the first turn](../packages/codegen-js/tests/programs/cancel-before-first-turn.js). The body of the function needs nothing for it.

**A lent place keeps the indices of the start.** Its accessor receives by value [each index that can change](../packages/codegen-js/tests/programs/lent-items.js) while the task runs. That of a followed parameter does the same, for the observer that the call leaves.

**`$cancel` calls `return()` on the generator.** It leaves the suspended calls through their `finally` blocks, innermost first, and skips every `catch`. The drops need no other code. `$tasks.current` and `outer` give the tasks whose code runs, `starter` the ones that lent them something. A task forgets the starters that have ended, so a [long chain of starts](../packages/codegen-js/src/tasks.rs) keeps no task that has nothing left to cancel.

**A queue is a ring of tasks**, so a cancelled task leaves it at once, wherever it stands. A sleep finds its place from the end of its queue: many sleeps that each end before the previous ones cost a long walk.

**`$run` gives the turns in a loop.** Without a ready task it sets one timer for the first end and returns to the host. The loop reads the clock again when the timer rings, so a timer that rings early ends no sleep. The loop also catches the [limits of the engine](#31-module), because a turn started by a timer has no other caller. An entry with a result or an error adds a callback, which reads the outcome with `$result(task)` once the last turn is over.

**`defer_drain` is `yield* $join()`** in the [`finally` of the entry](../packages/codegen-js/tests/programs/detached.js). This block also gets a `catch` that calls `$limit`: a limit reached by the entry ends the program before the detached tasks go on.

**A [blocking call](../packages/codegen-js/tests/programs/blocking.js) runs the generator with one `next()`.** Nothing yields while `$tasks.blocking` is above zero. `$pause` keeps the thread with `Atomics.wait`, which browsers refuse on their main thread, so it stops a page with a message.

**`$forward` has a second text in a module with tasks.** It also guards the generator that a call gives, since its failure comes later than the call.

### 3.8 Observers

The [observers and the sources](intermediate-representation.md#36-reactivity) are those of the IR. The runtime is in [observers.rs](../packages/codegen-js/src/observers.rs) and does what the graph of [the shared operations](../packages/operations/src/observers.rs) does. See a program with [a `state`, a derived value and a `watch` block](../packages/codegen-js/tests/programs/state-derived-watch.js), and one that [gives a source to a function](../packages/codegen-js/tests/programs/source-handle.js).

```js
$watch(log, () => show(count, $count));
$change($count);
count = 2;
```

**A module holds only the lines that it needs.** The text of a helper marks the lines that serve parts of a place, derived values, `watch` blocks or tasks, and `Uses::select` leaves out the others. The texts of the tasks have such lines too, so the scheduler of a program without observers knows nothing of them.

**A source has nothing until someone reads it.** `$source()` is an object with one empty field. Without parts, this field receives the readers. With parts, it receives the root of a tree of nodes, made by the reads: a node has readers and parts, and leaves the tree when it has neither. `$part` gives a handle, which is the way from its source and makes no node. `$among` gives an object that holds [the handles of its places](../packages/codegen-js/tests/programs/sources-among.js): `$read` and `$change` go on with each of them.

**The steps of a path are the keys of maps.** A field is its name. `"$length"`, `"$items"` and `"$present"` never meet one, because no identifier of Fa contains `$`. A map tells `5` from `5n`, so `$key` gives an item of a wide type [its number when there is one](../conformance/ir/level-6/integer-items.ir).

**The code of an observer takes no argument**, so its closure is `() => show(count, $count)` when nothing that it captures can change. Otherwise it follows the rule of the other closures.

**The array of dependencies of an observer also names its run.** Each run has a new one, and a node keeps for each reader the array of the run that read it last. A read is thus known at once, and the end of a run finds what it did not read again.

**With tasks, a run stands in the chain of `$tasks.current`.** It looks like a task that has ended, whose starter is the task that declared the observer: the tasks that it starts and the cancellations follow. `$run` calls `$flush` after each turn, and `$detach` tells the current run about its task.

**`defer_drain` is `$flush()`** in an entry that is not async, and `$join` starts with it in the others.

### 3.9 A page

For the target `web`, the generator writes [a script](../packages/codegen-js/src/page.rs) instead of a module. It is a classic script, so a page opened from a file runs it too.

```js
"use strict";
{
	const process = { … };
	// dom/Text.dom.js
	const $file0 = (() => { …; return { create, value, fontWeight }; })();
	const $elements = new Map();
	{
		// the functions and the runtime of the program
		let $close;
		$file1.start(() => {
			$close = $run(main);
		}, () => $close?.());
	}
}
```

**The files of the renderer stand outside the block of the program.** A function named `document` in the program then hides nothing from them. Each file is in a function of its own, so two files can use the same names, and two packages with the same text keep their own values. The checker gives [the text without its `export` words](../packages/checker/src/components/exports.rs), with the exported names.

**A function of the platform changes numbers into elements.** The program knows an element by the number of its instance, and `$elements` holds the element of each number. `create` adds it and `destroy` removes it, also when the file has no `destroy`.

**An event is a task.** `$event` puts it in the queue of the ready tasks, then gives the turns until nothing is ready, so the display is up to date when the event returns. An event that comes during a turn only waits in the queue. `$received` copies the arrays, the bytes and the objects of the page without their functions, and gives `undefined` for `null`.

**Two calls of the page are not events.** `$answer` calls a function that gives a value at once, and a stop in it ends the page as one in a turn does. `$write` wraps the function of a mutable property: a `set` called before this function returns belongs to the block that runs it, and a later one is an event.

**A turn leaves time to the browser.** Tasks that yield can follow each other for ever. Once they have run for 8 ms, the loop continues after a `setTimeout`, so the page shows its changes and receives its events.

**`$run` never reports a deadlock in a page**, because an event can come. It gives the function that closes the program, which cancels the entry. The program then no longer waits for its detached tasks, and nothing runs any more. A page that closes during a turn does all this at the end of the turn. After a stop, the loop no longer gives any turn: the error is in the console of the browser, and the display stays as it was.

### 3.10 Functions of C

A program that [calls C](foreign-code.md) starts with [the functions that reach it](../packages/codegen-js/src/foreign.rs), over `bun:ffi`. Each foreign function is written with its own name, and receives its arguments like any other:

```js
function split(value0, value1) {
	const block1 = new DataView(new ArrayBuffer(8));
	block1.setFloat64(0, value1.value, true);
	const result = ($functions[2] ??= $link("modf", "f64", "f64", "ptr"))(value0, block1);
	value1.value = block1.getFloat64(0, true);
	return result;
}
```

`$link` looks for the function at its first call. C gives and receives `null` for a missing pointer, so the calls convert it from and to `undefined`.

### 3.11 Functions of the platform

A [function of the platform](platform.md) comes from a JavaScript file of the library, which the module includes in a block of its own. It gives the functions that the program calls, and nothing else of it is visible. The functions then have [their usual form](../packages/codegen-js/src/platform.rs).

An async one goes through `$external`. This helper calls the function with an `AbortSignal`, and leaves the turn. The end of the promise wakes the task, like an [event of a page](#39-a-page). Leaving the generator aborts the signal.

### 3.12 Workers

The [workers](threads.md#threads-in-javascript) run on other threads of the host. The [runtime](../packages/codegen-js/src/workers.rs) is the same in a page and on Bun, except for the lines that open a thread. A program without actions holds none of it.

```js
const $lane = $ownLane();
const $actions = [reserve];
const $shared = new Map([[0, value => () => (value)]]);
const $mail = $mailbox();
…
if ($lane > 0) {
	$serve();
} else {
	$run(main);
}
```

**Each lane runs the text of the program.** Lane 0 is the program. On Bun, `new Worker(import.meta.url)` receives its number as the last argument of the process. In a page, the script is a function, `$page($lane)`, whose text goes in a `Blob`: a page opened from a file can't load a worker from another file. There, the files of the elements are left out, since they need the document.

**An action is a position in `$actions`**, the functions that some `act` gives to a worker. Every lane has the same list.

**`$shared` holds the module values that actions read.** No action can use one that changes, so each lane receives them once, as soon as the entry has exposed them. A function of the list copies the value at each read, as the getter of the entry does.

**A handle is a `$Worker`.** It holds the contents until something sends the worker to a lane, then a number. A number is unique in the program, because it holds the lane that gave it. So a worker that nobody calls costs one object.

**The mailbox of the program knows everything.** `$route` receives the messages of every lane, its own included. It counts the actions, for the end of the program, and the handles that each lane received. `FinalizationRegistry` tells a lane that its object for a worker is gone. The lane then says how many handles this object stood for, so one that is still on its way keeps the worker.

**`$pack` looks at every value that crosses.** `postMessage` copies an ordinary value itself. It refuses a function, which a [hidden field](#record-sharing) can hold, and a value a few thousand levels deep. It would also copy a handle. A value with one of these travels as the list of its objects, with the links between them. Looking costs about a third of the copy for records, and little for an array of numbers.

**`$post` sends the messages at the end of each turn**, after the pending `watch` blocks. In a lane, it also says whether detached tasks still run there and, in a program with tickets, whether nothing but a message can wake it. The program reports a deadlock when all of its lanes said so after their last message.

**A stop in a lane** writes its message there. On Bun, the status of the thread that closes becomes the one of the program. In a page, the error of the lane ends the turns.

## 4. Presentation

Each rewrite works on the JavaScript tree and keeps the order in which the calls and the checks run.

| Rewrite | From | To | Why the order holds |
| --- | --- | --- | --- |
| Fold a temporary | `const $0 = f(a); const $1 = $0 + b;` | `const $1 = f(a) + b;` | See below |
| Fold a constant | `const $1 = 8; point.x = x; point.y = $1;` | `point.x = x; point.y = 8;` | A literal reads nothing and has no effects |
| Fold a record copy | `const $0 = {x: 1}; const line = {start: {...$0}};` | `const line = {start: {x: 1}};`, but `{start: {...point}}` from `const $0 = point;` | The initializer runs once. A new value needs no copy, a place keeps it |
| Drop an unread declaration | `const error = $caught.value;` never read | Nothing | The payload is a plain field and the handler still checks the exception |
| Drop an unused temporary | `const $0 = f(a);` never read | `f(a);`, or nothing when the value holds no call and no check | The call still runs |
| `while` | `while (true) { if (!c) break; … }` | `while (c) { … }` | The test runs at the start of each round in both forms |
| `&&` | `let $0 = a; if ($0) { $0 = b(); }` | `a && b()` | `b()` runs only when `a` is true in both forms |
| `\|\|` | `let $0 = a; if (!$0) { $0 = b(); }` | `a \|\| b()` | `b()` runs only when `a` is false |
| Conditional | `let $0; if (c) { $0 = a; } else { $0 = b; }` | `c ? a : b` | One side runs in both forms |
| Boolean conditional | `test ? true : false`, `test ? false : true` | `test`, `!test` | Both evaluate the Boolean test once |
| `?.` | `p === undefined ? undefined : p.home.city`, `p !== undefined ? p[0] : undefined` | `p?.home.city`, `p?.[0]` | Only a present value leads to a member read |
| `??` | `p === undefined ? b() : p`, `p !== undefined ? p : b()` | `p ?? b()` | See below |
| Negated equality | `const $0 = a === b; if (!$0) …` | `if (a !== b) …` | The test reads the same operands; only the operator changes |
| Template | `"fib(" + String(i) + ") = " + String(n)` | `` `fib(${i}) = ${n}` `` | Same operands in the same order |

**Folding a temporary** replaces its single read by its value. The last declaration before a statement folds into it under the following conditions.

- Its local is a temporary, read exactly once in the function and never assigned.
- Its type contains no plain `None` leaf. Keeping that temporary preserves the source type for a later copy. A folded literal keeps its layout so the same copy rule applies to it and to a place, even in a branch that cannot reach the receiver.
- When the read copies, the initializer is a call or has no visible effects. Selecting fields from a folded literal could otherwise omit a call or change the order of checks.
- The read runs every time the statement runs. This excludes the right side of `&&`, `||` or `??`, either branch of a conditional and the test of a loop.
- No call or check of the statement runs before that read.
- The initializer makes no change through a place. A removal must run before even the first plain read in the following statement.
- The expression that results nests at most 128 deep (`MAXIMUM_EXPRESSION_DEPTH`).

A call that waits follows the rules of a call. It takes parentheses as an operand, as in `(yield* two()) + 1`. A place that a closure borrows never takes the value of a temporary, because each call of the closure reads it again.

Declarations fold one at a time, from the last one backwards, each judged on the statement as the previous folds left it. A local read moves only across folded temporaries, never across an assignment. A call never moves before the read of [a place that it could change](../conformance/level-3/references/replaced-operands.fa). The local called indirectly and the local named by `expose` both count as reads. Binding a function runs no user code. The order checks still apply to its captures, to indirect calls, module reads and table updates.

**Only a constant can cross another statement.** The count of reads records the position of the reader from the end of its block. For a single-use temporary initialized with a number, string, Boolean or `undefined`, the same fold tries that statement directly in the remaining block. It still has to find the whole local there. The literal reads nothing, calls nothing and cannot fail. An update can therefore write `point.y = 8` after writing `point.x`. A read of `point.x` for a swap must see its old value, and a call can print or fail. Both keep the ordinary order rules.

**A read or a change of an observed place goes before the temporaries that it does not need**, so that they still fold into the statement after it: `$change($count); count = $add(count, 1, …);`. It runs no code of the program and changes no value. It never crosses a call, which can read a source too.

**The depth is bounded** because a function can chain thousands of temporaries, each read once by the next: a template with as many parts does. Folded into one expression, they would overflow the stack of the generator, then the one of the JavaScript engine. Past the bound a temporary keeps its name, and the fold starts again from it. The merges below follow the same bound.

**Dropping an unread declaration** uses the same counts. With zero reads and zero assignments, including writes through a field, a declaration disappears if its value has no visible call or check. The handler declares its payload like any local. Reading `$caught.value` has no effect because `$Failure` stores a plain field. The catch and rethrow of host exceptions stay. An effectful initializer keeps its declaration for a source local and runs as an expression for a temporary. The pass never revisits an earlier declaration whose only reader just disappeared.

**`&&`, `||` and the conditional** apply when each side is one expression after folding, and when no side reads the local: the new form declares it in the same statement. They apply to a named local as well as to a temporary, since the lowering writes a declaration straight into the declared local. The result of a temporary folds again into the statement that reads it. A conditional inside the first side of a conditional takes parentheses.

**A Boolean conditional** gives the test itself when the arms are `true` and `false`, and its `Expression::negated` form for the reverse order. A merged conditional comes from an IR `if`, whose validator requires a Boolean condition. The translator's own tests are comparisons, kind tests or Boolean combinations of them. There is no conversion from JavaScript truthiness. The test runs exactly once and neither literal has effects.

**An optional read** uses the same test as `??`, with either equality and either order of the operands. The absent arm must give `undefined`. The present arm must read a path beginning at the exact tested place, including its indices. The guard goes on the first step after that prefix, keeping later guards in place. Thus `user?.home.city`, `user.home?.city` and `user?.home?.city` guard different steps. Fa never gives `null`. Both forms evaluate the base first and skip the remaining steps on absence. On presence the old form repeated a plain place read with no intervening effect. The new form reads it once, then evaluates the same steps in order. A temporary holding a call can now fold into the base and the call still runs once.

A different root or prefix, a different absent value or a copy such as `{...user.home}` keeps the conditional. If a later store needs a copy, the fold keeps the name of an optional read so the copy can still use its type and preserve absence, as in `const saved = $2 && {...$2};`.

**`??`** applies to a conditional that tests a place against `undefined` and gives that same place on the other side, once the test that a merge left as a temporary has folded into it. Both forms read the place first, then run the other side only when the place is `undefined`: a value of Fa is never `null`, so `??` tests exactly that. Reading a place has no effect, so reading it once instead of twice changes only the count of its reads, and a temporary that held it folds in turn: `const $0 = find(1); console.log($0 === undefined ? fallback(2) : $0);` becomes `console.log(find(1) ?? fallback(2));`. The right side of `??` runs on some paths only, so nothing folds into it. A chain reads `first ?? second ?? -1`: the printer writes a `??` on the left of a `??` without parentheses, and keeps them around `&&`, `||` and a conditional. A copy folded into a `??` stays around each place it may give, as through a conditional, and the copy of its left side keeps `undefined`: `(first && {...first}) ?? {...second}`.

**The negation of an equality is the other equality.** `Expression::negated` is the one place that negates: it removes a `!`, turns `===` into `!==` and back, and keeps the `!` before any other operand. The translation writes `!` through it, and so do the fold and the `while` rewrite: a read under a `!` takes the negated value of the temporary, so `const $0 = a === b; if (!$0)` becomes `if (a !== b)` and `while (true) { if (count === 3) break; … }` becomes `while (count !== 3)`. `!(a === b)` and `a !== b` agree on every value of JavaScript, `NaN` included. An ordering keeps its `!`: with `NaN`, `!(a < b)` is true and `a >= b` is false. The rule lives in the presentation because the direct translation never writes an equality under a `!`: the operand of `not` is always a local there.

**A template** needs a text among the joined values: `a + b` on two strings stays as it is. An integer or a Boolean constant is written as its text, a template that becomes a value of another one gives it its parts, and a template without any value is a plain string.

## 5. Tests

| Test | Checks |
| --- | --- |
| Golden files | An IR program and the JavaScript expected for it, side by side |
| Runs | Each program of the IR corpus (`conformance/ir/`) is generated, run with Bun, and compared with the output, the exit status and the standard error it announces |
| Presentation off | The same runs with the direct translation only: both forms behave the same |
| Limits (`tests/limits.rs`) | The conditions for the `try` around the entry, the rethrow of other errors by `$limit`, the folds and merges bounded in depth, and console calls of 256 arguments or with every byte of a string |
| Tasks (`tests/tasks.rs`) | Async tests, the limits of the host in a later turn, the names that the runtime reads, and a timer that rings early |
| Pages ([driver](../packages/driver/tests/page.rs)) | Applications that run with a small document written for the tests: events, sleeps, the order of the start, a stop, a worker that computes |
| Refusals (`tests/refusals.rs`) | Native integer ranges and enumeration members outside `Int53`, and exact wide constants |

The [level 2 IR programs](../conformance/ir/level-2/) exercise the operations directly. The driver also runs [Fa programs](../conformance/level-2/) through the interpreter and both JavaScript styles.

## 6. Decisions

### Floats

Decided by Fable on 2026-12-20.

JavaScript numbers implement `Float64` directly. Only integer operations normalize zero. For floats, `1.0 / -0.0` must give `-Infinity`, so the console converts the value to text at the point of printing.

Decided by Fable on 2026-12-20: the float floor quotient is one helper, `$floorDivide`, with the operations of the interpreter; the remainder is the existing `$floorRemainder`; the power is `Math.pow`.

Decided by Fable on 2026-12-20: the functions of one float are those of `Math` and `Number`, and `round` is the one helper `$round`, because `Math.round` rounds a half up and the IR rounds it away from zero.

Decided by Fable on 2026-12-20: a `Float32` is a number holding a binary32 value. Its operations are the `Float64` expressions inside `Math.fround(…)`, and nothing more: no second set of helpers. A store of a `Float32` into a `Float64` writes nothing. A `Float32` constant is written as the IR writes it, every digit, since the short form would need the type of each constant. Printing needs the type, so it is the one helper, `$float32Text`, chosen by the printed form as an enumeration chooses its lookup.

### Optionals

Decided by Fable on 2026-12-20.

`none` is `undefined` and an optional is its value or `undefined`, as the [documentation](../documentation/values/optionals.md) says: no optional is boxed, so going in and out of one is a plain store, and `x is none` is `x === undefined`. Only the text of `none` needs code, `x ?? "none"`, which is what a JavaScript developer writes, and only where a text is made: a number or a Boolean that the console receives keeps its type.

### Record copies

Decided by Fable on 2026-12-20.

A record becomes an object literal in field order, including `undefined` for absent optional fields. A path uses the field names directly on either side of an assignment. The same `Int53` limit applies at every depth in the record type.

JavaScript objects share storage on assignment. To preserve [record value semantics](intermediate-representation.md#records), the translator makes the copy decision in `Translator::store`. A declaration, assignment to a local or field, operand of `record` or return copies a record read from a place, unless the [sharing rule](#record-sharing) shows that no change can be seen. The copy uses a spread for equal record types and lists the receiver's fields for different types, recursively. The spread of an array cannot be overridden, so a tuple copy is `[...pair]` when both types agree exactly and no item is a record, and otherwise lists every item, each nested record or tuple copied: `[entry[0], {...entry[1]}]`. An optional uses `value && {...value}` to preserve absence when its receiver can be `none`. A call borrows its arguments because the callee cannot write through them. Its result already belongs to the caller.

The tree keeps a copy as one node until printing. Folding a whole single-use temporary into a copy removes the copy around a call and keeps one copy for the final receiver around a place, on each side of a conditional. An object literal is new, but a record that it holds may still be the place it was given, shared while the temporary held it: the copy goes to each of them, at any depth, so `{start: point}` becomes `{start: {...point}}`. The fold selects the fields of the receiver by name. A literal can thus appear inside another literal, and a call runs once even if the result has several nested records. The same rules for order and number of reads apply as for other temporaries.

### Functions for large types

Added on 2027-01-02. A copy written in full at each use repeats the types inside it and the path that it reads. In the compiler written in Fa, one function took 438 KB, and Bun read 48 MB before any work.

- **One function for each pair of types, not one case of a shared `switch`.** An engine optimizes a small function that always sees the same objects. Recursive types keep their `switch`, because a table stores the number of its comparisons.
- **The limit is a number of parts, not a length of text.** Both compilers count the same parts before they write anything. With 4, 8, 12 or 24 parts, the compiler takes 13.6, 13.6, 13.6 or 14.2 MB: 12 keeps most programs as they were.
- **What it costs.** An engine does not inline such a function. An equality of 29 parts in a loop that does nothing else takes 24 ns instead of 14. A copy takes the same time, and the compiler on Bun checks a package in a quarter less time.
- **What it leaves.** The text of a large value is still written in full at each use, mostly in the messages of `assert`.

### Structural records

Decided by Fable on 2026-12-20.

- **A wider object follows the same sharing rule.** A call passes it directly. A copy lists the fields of the receiver wherever the record types differ, including in a folded literal. Equality reads the fields of the [accepting type](intermediate-representation.md#structural-records) and printing reads those of the operand type. Neither can reveal an extra field.

### Record sharing

Decided by Fable on 2026-12-20.

Copying at every store protected nothing in most programs: `const address = user.address` when neither is ever changed, `return result` of a record built in the function. The generator now shares by the rule of [section 3.3](#33-statements-and-values), and copies only where a change could be seen. The rule reads two properties of each local from the whole function before translating it, so the order of the statements and the loops do not matter. Its soundness rests on two rules of the IR: a function never assigns a field through a parameter, and a call may borrow its arguments.

- **Both properties come from the whole function.** A local changed after a store, or in a later round of a loop, still makes that store copy.
- **A store into a field always copies**, since it changes the local that receives it. An operand of `record` follows the local that receives the record.
- **A fold keeps the copy around a place.** Once a temporary can share, `const $0 = point; const line = {start: {...$0}};` must become `{start: {...point}}`, never `{start: point}`. The copy disappears only around a value that is new.
- **The `&&` of a copy follows its receiver.** The same store decides whether to copy and whether the copy keeps `none`, so both questions are answered at one place: the copy node holds the type of its receiver.
- **What it leaves.** The rule looks at locals, not at the uses of each value: `local edited = base` copies when `edited` is changed, even if `base` is never read again, and `local line = record(point); return line` copies `point`, even though `point` dies with the call. When the [ownership pass](lowering.md#5-ownership) writes `move(point)`, the value transfers without a copy.

### Record equality and printing

Decided by Fable on 2026-12-20.

- **Compare in place.** A record operand is a place, so each field read can repeat the path without repeating a call. A balanced tree of `&&` or `||` keeps the generator stack shallow even for a wide record. The printer writes the tests in order on one line.
- **Use one template and one quoting helper.** `to_text` and both consoles share the template. The same template parts join with surrounding text or other console arguments. Only a string field needs `$quote`, and the printer includes it only when a call remains.

### Presentation of `??`, negated equalities and shorthand fields

Decided by Fable on 2026-12-20.

- **`??` is written `??`.** A developer writes `name ?? "anonymous"`, not `name === undefined ? "anonymous" : name`. The rewrite belongs to the presentation: the direct translation has no conditional, only the `if` of the IR, and it stays the reference the presented style is compared with. It runs at the root of a statement after each fold, where the merge has just made the conditional, so it needs no second walk of the tree.
- **The negation of an equality is the other equality**, in the presentation for the same reason: only a fold puts an equality under a `!`. Orderings keep their `!` because of `NaN`.
- **Shorthand fields are printed**, in both styles: the shorthand is a spelling of the same object literal, like `else if` is a spelling of the same `if`.
- **What it leaves.** A conditional whose test is a named local (`const missing = p === undefined;`) stays a conditional, since its test does not fold.

### Presentation of `?.`, Boolean conditionals, constants and unread errors

All four rules belong to [presentation](#4-presentation). They change the tree after direct translation, which remains the reference for the two styles.

- **Optional reads.** Decided by Fable on 2026-12-20. Recognize `?.` alongside `??` when folding exposes the test. The printer uses the usual path spelling for fields and items.
- **Boolean conditionals.** Decided by Fable on 2026-12-20. Choose the test or its negation when merging the branches. This also handles a test that stays a named local.
- **Constants.** Decided by Fable on 2026-12-20. Let the single-read fold reach a later statement only for a literal. This keeps update operands that read or call in order.
- **Unread errors.** Decided by Fable on 2026-12-20. Translate the payload binding as an ordinary declaration and let the existing unused-declaration rule remove it. Direct output keeps the binding.

### Tuples

Decided by Fable on 2026-12-20.

- **A tuple is an array.** The documentation says so, and a JavaScript developer writes `[1, "one"]` and `pair[0]`. The literal, the copy and the printed text ask `fa_ir::is_tuple`; the path is the one of the IR (`fa_ir::step` through `Place::resolve_from`), so equality and the printed text need no line of their own.
- **A copy lists the items when one of them needs its own copy.** `{...line, start: {...line.start}}` overrides a field after the spread, which an array literal cannot do, so `[entry[0], {...entry[1]}]` names each item instead. A flat tuple keeps the spread, `[...pair]`, and an optional copy keeps `none` as a record's does: `pair && [...pair]`.
- **The sharing rule is the one of records**, with no case of its own: it reads locals, not types.

### Bounds on checked operations

Passing two numeric literals for a narrower range keeps integers as plain numbers and shares one helper across all ranges of an operation. A helper per range would repeat the arithmetic and the stop. Looking up bounds by type name would fail for source aliases. The bounds are ordinary call arguments of depth zero, so the presentation already preserves the order and depth of checks. Programs using only `Int53` keep the same calls and helper bodies byte for byte.

### Original output rules

Decided by Fable on 2026-12-20.

- **Helpers for the checks, not inline tests.** `$add(i, 1, …)` reads better than a test after each operation, and the engines inline a function this small.
- **Integer operations prevent `-0` where it is made.** Every later use can rely on a single integer zero.
- **A JavaScript tree between the IR and the text.** Folding needs nested expressions, which the IR does not have by design. The tree is small and private to the generator.
- **One `try` around the entry for the limits of the engine.** A handler on the whole process (`uncaughtException`) would act on the host of a library. A counter in every call would cost time even in programs without recursion. [Section 3.1](#31-module) gives the current conditions for the handler.
- **The helpers are written at the end of the module**, only the ones the program uses. The same helpers serve all source files compiled together.
- **One template for a console call that JavaScript could format.** The other way, a helper that escapes `%`, would change the text of every such call and hide the arguments.

### Unions

Decided by Fable on 2026-12-20.

- **Use JavaScript values directly.** The `typeof` tests distinguish numbers, bigints, Booleans and strings. The value `undefined` identifies `None`. Where object representations compete, the generator distinguishes typed byte arrays, ordinary arrays or tuples, and objects with or without a tag.
- **Compare by domain.** Two [fixed integer kinds](../conformance/ir/level-1/integer-representations.ir) can denote the same mathematical value. Equality across their representations accounts for that case. In a [mixed numeric union](../conformance/ir/level-1/numeric-kinds.ir) containing distinct domains, strict equality distinguishes `3` from `3n`.
- **Guard record operations by kind.** The [sharing rule](#record-sharing) still decides when to copy. Equality reads the accepting record's fields for each shared kind. A scalar uses strict equality, preserving the rules for NaN and both zeros.
- **Use the selected value's text.** A scalar union without an enumeration gives `String(value)` in `to_text` or `${value}` in a template. A possible `none` gives `value ?? "none"`. Records use their usual templates. Inside a record, a string beside a number gives `typeof item === "string" ? $quote(item) : item`. Both consoles and `to_text` use the same branches.

### Fields

The [flag operations](../packages/codegen-js/tests/programs/flags.js) use a JavaScript number for up to 32 paths and a BigInt for 33 through 128 paths, including when the high bits are clear. A numeric union or difference uses `>>> 0` to restore unsigned bit 31. `!(left & ~right)` tests subset for both representations. Integer conversion uses the same representation change as a store between integer widths.

`$flagNames` selects the paths in declaration order. `$flagText` closes and opens groups at the first differing path segment, including when the set occurs inside a record.

### Enumerations

Decided by Fable on 2026-12-20.

- **Keep the underlying number.** Copies, `===`, `!==` and the number kind test apply directly. Every member must fit `Int53`.
- **Write the lookup where the name is printed.** Both consoles and `to_text` use the same [printed form](#33-statements-and-values), including the usual branches for unions and absence. Sharing a single table per enumeration can wait for the work on sharing record templates.

### Tagged types

Decided by Fable on 2026-12-20.

- **Number full tags in lexical order across the program.** Function order has no effect. Every named union uses the [same layouts and tests](#33-statements-and-values), including inside a larger union.
- **Keep the tag with the member.** A data step reads inline object fields or `.value`. A whole inline object leaves the member through a fresh literal that lists the fields. Copies and equality use the record rules for each shared tag.
- **Print according to the [IR tag](intermediate-representation.md#tagged-types).** A named member normally prints its name and any data. A transparent tag retains the same tests and equality but prints only its data. The rule applies to literal members and anonymous object alternatives. A shared path reads or writes the common field directly on an inline record.

### Errors

Decided by Fable on 2026-12-20.

- **An error is thrown as an exception**, as the [documentation](../documentation/values/errors.md) says: a call that fails needs no code, and `return`, `break` and `continue` cross a `try` as they cross a block.
- **One constructor holds the value**, where the documentation speaks of one class per member: the error is already a value of the program, with its own kind tests, equality and printing, so a class per member would be a second representation of the same thing. The class does not extend `Error`, so a failure captures no stack.
- **A handler throws again what is not a failure** before it reads the value: a stop, a limit of the host and an error of the host are not errors of the program.
- **A thrown record follows the sharing rule** of a `return`, with the `error` of the handler as its receiver when a handler of the function catches it.
- **The entry prints its error from its error type** with the printing that exists. That printing reads places, so the generator gives the entry one more local before it translates. A program that may reach a limit of the host keeps the `try` of the limits around the handler of the entry: two `try` statements, one rule each.
- **What it leaves.** Throwing an error again wraps it in a new `$Failure`.

### Arrays

Decided by Fable on 2026-12-20.

- **Use a JavaScript array.** The tuple literal and kind tests already give the right representation. Length and proven indices use the corresponding JavaScript operations directly.
- **Share by the [record rule](#record-sharing).** An item assignment marks the root as changed. A copy spreads scalar items or maps the item copy over the array.
- **Compare and print by item type.** The [translation](#33-statements-and-values) applies field equality after a length test and field printing before joining the items. In a callback, an item and its counterpart are places, so both operations can descend through further fields and indices.
- **Only the active items are represented.** Dynamic, growing and inline arrays all use this layout. A bound on the initialized prefix or a constant capacity comes from the checked program.

### Pools

A [pool](pools.md) is a JavaScript array whose index is the slot. An element that leaves is a hole of this array, so `slot in pool` tells whether a slot holds one. Two properties of the array hold the free slots and the number of elements that left each slot. They are absent until an element leaves.

### Cells

A [cell](threads.md) is an object with one field, `{ contents: … }`. A copy of a handle is the same object, and a change of the contents is a store in its field. The [parked tasks](../packages/codegen-js/src/tasks.rs) stand in a `Map`, by ticket. A copy of a record inside the contents is always a real one, since any other handle can change them.

The handle of a [worker](#312-workers) is a `$Worker`, and its contents belong to another lane. `$look` reads what it shows, for the observer that runs.

### Array operations

Decided by Fable on 2026-12-20.

- **Use the host methods directly.** The [translation table](#33-statements-and-values) needs no bounds checks or helpers. An empty array gives `undefined` on `pop`, the representation of `none`.
- **The [sharing rule](#record-sharing) applies to every written place.** It covers the array itself, an inserted value and the items of a slice, including when a temporary folds into a copy.
- **[Stable sorting](../packages/codegen-js/tests/programs/array-reordering.js)** compares values by order. The numeric comparator avoids subtraction of mixed integer representations. Equal signed zeros retain their order. NaNs follow all ordered values.

An assignment in the IR evaluates its right side first. JavaScript resolves the destination first. A block holds the result when the right side can replace an object on the way to the destination: a removal, a call that borrows this object, or a wait. For example, `items[0].x = call array.take(items, 0)` writes to the item that just shifted into position zero.

### Strings

Decided by Fable on 2026-12-20.

- **A string is a JavaScript string**, which is already a sequence of UTF-16 code units: `length` is `.length`, `unit_at` is `text[index]`, `code_unit_at` is `charCodeAt`, `code_point_at` is `String.fromCodePoint(text.codePointAt(index))`, as the [documentation](../documentation/values/strings.md) says. There is no helper.
- **The index is proven**, so a read writes no test, as an index into an array writes none.
- **A read takes any expression**, and `.length` too: one node of the tree, `Expression::At`, holds the text and the index as operands, so the order of evaluation and the folds are those of every other operation, and a temporary folds into the text, `(first + second)[1]`.
- **No helper for the output.** Bun and Node write U+FFFD for a lone surrogate on both consoles and in the `error:` line, as the [IR](intermediate-representation.md#32-output) asks.
- **[Text methods](../packages/codegen-js/tests/programs/text-operations.js)** use the host string operations. A replacement keeps dollar signs literal, including a computed replacement evaluated once. An empty separator splits by code unit. `Intl.Segmenter("und")` gives extended grapheme clusters. Code point iteration and the length of the UTF-8 encoding use separate operations.

### Byte sequences

[Byte values](../packages/codegen-js/tests/programs/bytes.js) use `Uint8Array`. A slice owns its bytes. The ordinary sharing analysis permits sharing a read until a copy is needed to preserve independence. The equality helper compares length and content. Output lists decimal byte values in brackets.

[UTF-8 helpers](../packages/codegen-js/tests/programs/utf8.js) reuse `TextEncoder` and `TextDecoder`. Both decoding modes set `ignoreBOM` to retain an initial U+FEFF. A failed strict decode locates the start of the first invalid subsequence for the checked error branch. Lossy decoding returns a string directly.

### Tasks

- **Generators, not `async` functions.** A cancellation runs the drops before it returns, and a Promise always continues later, so the turns could not follow the order of the IR.
- **One scheduler per module.** A process runs one entry or one test, so the state is a constant of the module.
- **The function and its arguments apart.** `$start(load(1))` would hide the arguments in the generator. A task cancelled before its first turn could then destroy them only with code in the body of each function.
- **`return()` for every cancellation.** The `finally` blocks already hold the drops. The wait of the runtime uses one too, to forget the task that left.

### Observers

- **The graph is written in JavaScript**, and not taken from a library of signals: the order of the runs, the moment when they start and the end of what a run leaves are those of the IR.
- **Lines chosen in one text**, and not two texts of a helper, which could drift apart.
- **Loops, and no recursion**, in what follows the graph: a chain of derived values can be [as long as the memory allows](../conformance/ir/level-6/long-chain.ir).
