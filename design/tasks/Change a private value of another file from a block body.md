---
status: backlog
priority: P2
milestone: beta
area: Checker
tags: [checker, level-6, effects, modules, reactivity]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Change a private value of another file from a block body

A file keeps a private `mutable` or `state` value and exports the functions that change it. A `state` value can't be exported, so this is the only way to share one. In another file, a function with a block body can't call these functions:

```fa
-- store.fa
state names: Array<String> = []
export namespace = {
	function add = (name: String) mutates names => names.push(name)
}
```

```fa
-- main.fa
use { add } = folder.store

function save = () => {
	add("Ana") -- EFF003: declare the place this function changes with `mutates`
}
```

The error asks for `mutates names`, and this file has no name for `names` (`EFF008`). Today `() => do { add("Ana") }` works, because the effects of a single expression are inferred.

## Choices

- **Count the change without a declaration.** A change of a value that the file can't name needs no word in the signature. The checker still counts it for the callers, as for a single expression, so it checks the body before them. No new syntax, and the reader of `main.fa` learns nothing useful from a name that it can't use.
- **Name the file**, `mutates folder.store`, for every private value of this file. The signature says more, but each caller of a caller has to write it, and a new private value of the store changes what the name covers.

The first one is recommended.
