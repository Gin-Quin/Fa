---
status: backlog
priority: P2
milestone: alpha
area: Modules
tags: [modules, javascript, defaults]
---

# Keep standalone bindings visible to field defaults on JavaScript

Take the [integer example](Include%20omitted%20field%20defaults%20in%20module%20initialization.md#integer-default) as a standalone `main.foreign.fa`. Replace `export function =` with `function play =` and append `play()`.

On `bdea60c47` and `832295fce`, `fa check main.foreign.fa` accepts it. Running on Bun prints `initialize`, then fails inside `play` with `ReferenceError: offset is not defined`. The emitted JavaScript defines `offset` inside `main` and reads it in a separate function. With `Holder { item = offset }` both revisions print `initialize` then `{ item = 37 }`. Require that same output when the field is omitted.
