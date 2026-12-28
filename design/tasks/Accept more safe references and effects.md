---
status: backlog
priority: P4
milestone: beta
area: Checker
tags: [checker, level-3, references, effects]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Accept more safe references and effects

The checker refuses these programs although they are safe. Each one has a short rewrite that works today, so none of them blocks a program. Accept one only when a general rule covers it, without a new case in the checker.

| Program | Refused with | Write today |
| --- | --- | --- |
| `if scores.size > 0 { scores["a"] = 1; first(scores) }`, where `first` asks for `scores.size > 0`. A write of an entry never makes a map smaller, but the size counts as unknown after it. | `E-CONTRACT-1` | Test the size again after the write. |
| `let limits = { low, high = low + 1 }`, then a call that asks for `limits.low <= limits.high`. A field keeps its own range, not its relation with another field. | `E-CONTRACT-1` | Test or `assert` the relation on the record. |
| `if rows[0].length > 0 { rows[0][0] }`. A fact names a local and its fields, not an item selected by an index. | `E-ERR-3` | `use row = rows[0]`, then test `row.length`. |
| `holder.act(named)`, where `holder` is a parameter and `named` a module value. The stored function could change `named` through the module, and a caller does not check the functions inside its arguments again. | `REF013` | Take the function itself as the parameter: each caller is then checked with its own function. |
| `let given: Map<String, Handle?> = handles`, where `Handle` has a destructor. Another value type rebuilds the map entry by entry, and a resource cannot leave an entry that way. | `MEM003` | Declare the map with the wider type. |
| `console.log(names.get("a")?.get(0))`, where each entry of `names` is a list of lists. A field after `?.` lends its place, but a lookup after `?.` gives a value. | `MEM004`, or `MEM003` with a resource | `use list = names.get("a")`, then test `list`. Or `copy` the result. |
| `try pick(rows).name = "b"`, where `pick` returns a `Row in rows`. A method can change the place that a call selects, but an assignment starts from a name. | `E-DECL-3` | `use row = try pick(rows)`, then `row.name = "b"`. |
| `add(() => { total += 5 })`, where `add` is a local function that also changes `total`, a variable around both. Each one captures `total` to change it, and the call counts the two captures as an overlap. The same program with a module value is accepted. | `REF013` | Let the callback return its change: `total += action()`. |
| `Map<Integer, Handle>.from([(1, open(1))])`, where `Handle` has a destructor. `from` copies the entries of its argument. | `MEM003` | Give the literal its type: `let handles: Map<Integer, Handle> = [(1, open(1))]`. |
| `action: () => Void = () => console.log(value, rows.length)`, where `value` is a parameter and `rows` a mutable variable around the function. A default closure is made by the caller, from one of the two sides only. | `REF021` | Give the closure in the call. |
| `items: Array<Integer> = rows`, where `rows` is around a local function that is also stored. The stored function holds a copy of `rows`, so a call has no place to lend. | `REF021` | Give the argument in the call. |
| `items: Array<Integer> = [count]`, after a pattern `{ count = load() }`. Only the function can run this default, and it cannot lend a structure to itself. | `MEM004` | Give the argument in the call. |
| `(try picker?.pick(handles))?.name`, where `pick` returns a `Handle in handles` and `Handle` has a destructor. The optional call gives a value, not a place. | `MEM003` | Test `picker is not none`, then use the call. |
| `function add = () mutates folder.value`, where `value.fa` holds `export mutable`. An effect names a value of its own file or an alias. | `EFF008` | `use value = folder.value`, then `mutates value`. |
| `run(() => work())`, where `run` is `<E: Error>(action: () => Void throws E) throws E` and `work` cannot fail. Nothing gives a type to `E`, and `Never` is refused there. | `GN015` | Give an error type, `run<Failure>(…)`, and handle it. |
| `let tasks = shelf.tasks` while a `watch` block or a started block reads `shelf.count`. This code uses the whole value that it names. | `MEM002`, or `REF013` with a task | `let count = shelf.count` before the block. |
