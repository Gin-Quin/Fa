---
status: backlog
priority: Non classée
area: Closures
tags:
  - concurrency
  - generics
  - native
  - closures
---

# Export generic function entries in split async builds

**Natively, a split build of an asynchronous package can't export a generic function value's entry.**
`fa build --target=native` of a package whose entry is `async function register = (handler: <T>(value: T) => Integer): Integer => { let task = start do { handler("hi") }; (await task) + handler(2) }`, `function top = <U>(_other: U): Integer => 7`, `export async function = () => { console.log(await register(top)) }` fails with `LLVM error: the entry fa.value_entries is no function`; `fa run --target=native` (JIT and `FA_JIT=0`) prints `9`. In an asynchronous program `async_value_entry` (`lower/tasks.rs`) makes every table entry a `fa.value_entries` global, which `export_entry` (`lower/generic_values.rs`, `define_generic_entry_in_file`) expects to be a function. The same for a capturing local generic function given there (`generic-declaration-value-captures.fa` as a package).

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)
