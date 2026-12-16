---
status: backlog
priority: P1
milestone: alpha
area: Modules
tags: [modules, defaults, javascript, native, tests]
---

# Include omitted field defaults in module initialization

On `72b6ef3b9`, call `play()` from the exported entry of `application/main.fa` in a package with this sibling `application/play.foreign.fa`.

```fa
function read = (): Integer => {
	console.log("initialize")
	37
}
let offset = read()
type Holder = { item: Integer = offset }
export function = () => {
	let data = Holder {}
	console.log(data)
}
```

Bun prints `{ item = undefined }` and native prints `{ item = 0 }`. Expect `initialize` once before `{ item = 37 }`. No resource is involved. A construction using a default must reach the [initializer dependencies](../../documentation/architecture/modules.md#module-level-values-and-initialization) of the expression it evaluates, including function calls, cycles and [implicit destruction](Initialize%20module%20values%20used%20by%20implicit%20destructors.md). An explicit field overriding the default must leave those dependencies unused.

Check the [resource default](../../packages/analyzer/tests/cases/modules/destructor-initialization-default.fa) and controls with `item: Token? = none` and `item: Array<Token> = []`. Neither control constructs a token, so neither should initialize a value read only by its destructor. Check both package analysis paths and edit followed by undo.
