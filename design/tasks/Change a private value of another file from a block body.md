---
status: done
priority: P2
milestone: beta
area: Checker
tags: [checker, level-6, effects, modules, reactivity]
ids: []
depends-on: ["[[Implement language level 3]]"]
---

# Change a private value of another file from a block body

A file keeps a private `mutable` or `state` value and exports the functions that change it. A `state` value can't be exported, so this is the only way to share one. In another file, a function with a block body could not call these functions:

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
	add("Ana") -- error: EFF003
}
```

This file has no name for `names` (`EFF008`). Only `() => do { add("Ana") }` worked, because the effects of a single expression are inferred.

## Result

The first choice below, decided by the lead on 2026-12-29. The [checker notes](../checker.md#effects) say how. The [conformance project](../../conformance/modules/level-6/private-values-in-block-bodies/) shows functions, methods, local functions and a cycle.

## Choices

- **Count the change without a declaration.** A change of a value that the file can't name needs no word in the signature. The checker still counts it for the callers, as for a single expression, so it checks the body before them. No new syntax, and the reader of `main.fa` learns nothing useful from a name that it can't use.
- **Name the file**, `mutates folder.store`, for every private value of this file. The signature says more, but each caller of a caller has to write it, and a new private value of the store changes what the name covers.

The first one is recommended.
