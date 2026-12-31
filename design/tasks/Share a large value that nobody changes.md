---
status: backlog
priority: P3
milestone: next
area: Language
tags: [language, memory, performance]
ids: []
depends-on: []
---

# Share a large value that nobody changes

A structure has one owner, so two values that both need the same table hold two copies of it. A [shared handle](../../documentation/advanced/memory-management.md#shared-handles) avoids the copy, but each one protects a state that changes: a reader of a `Mutex<Array<Integer>>` takes its lock.

The compiler in Rust shares the types of a program, the body of a function and the facts of a point between their users with a counted handle (`Arc`). The one in Fa copies them:

- The native generator gives each unit its own types, layouts and names. For the compiler itself, this was a quarter of the time that its 450 units take to write in a development build.
- The checker copies the known relations at each branch and at each function value.

[Keep a borrowed value in an object](Keep%20a%20borrowed%20value%20in%20an%20object.md) answers the first case, where an owner outlives the users. It says nothing of the second one, where no value is the last to be needed.

## To decide

- Whether a value that several owners read needs a type of its own, such as a read-only `Shared<Value>`: made once from a value that it takes, read as this value, with a `copy` that counts one owner more.
- Or whether the compiler does it alone: a `copy` of a large collection shares its block until one of the two owners changes it. The code stays as it is, but each write then tests the count of the block, and `copy` no longer says what it costs.

Measure both on the compiler first.

## Acceptance

- The decision is written in [memory management](../../documentation/advanced/memory-management.md), even if it is no.
