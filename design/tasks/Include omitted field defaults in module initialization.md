---
status: todo
priority: P2
milestone: alpha
area: Modules
tags: [modules, defaults, javascript, native, tests]
---

# Include omitted field defaults in module initialization

**A construction that omits a field counts like a direct read, at that construction, of what the default reads.** A construction that gives the field does not. This applies to [initialization order and cycles](../../documentation/architecture/modules.md#module-level-values-and-initialization), including dependencies through calls and [implicit destruction](Initialize%20module%20values%20used%20by%20implicit%20destructors.md).

Until [folded defaults carry destructor reads across files](Carry%20the%20destructor%20reads%20of%20a%20folded%20field%20default%20across%20files.md), this rule covers only defaults defined in the constructing file.

## Integer default

Call `play()` from the exported entry of `application/main.fa` in a package with this sibling `application/play.foreign.fa`.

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

On `72b6ef3b9`, Bun prints `{ item = undefined }` and native prints `{ item = 0 }`. Expect `initialize` once before `{ item = 37 }`. With `Holder { item = 42 }`, expect only `{ item = 42 }`.

## Resource default

Run the [package](../reviews/repros/alpha-drops/field-default/package.fa) whose [entry](../reviews/repros/alpha-drops/field-default/application/main.fa) calls [play](../reviews/repros/alpha-drops/field-default/application/play.foreign.fa). The omitted field creates a token. Expect `42` then `drop 42 37`. Bun prints `undefined` in place of 37 and native prints 0.

## Empty defaults

The [empty defaults control](../../packages/analyzer/tests/cases/modules/destructor-initialization-unused.fa) omits both `items: Array<Token> = []` and `item: Token? = none`. Neither creates a token. Expect only `0`, without initializing the value read by its destructor. Check both package analysis paths and an edit followed by undo.

Until [only evaluated code counts](Count%20only%20the%20code%20a%20declaration%20can%20run%20in%20module%20initialization.md#constructions-in-unevaluated-code), `self-param`, `dead` and `unused` get false `MOD007` errors and `parameter-given` initializes an unused value.
