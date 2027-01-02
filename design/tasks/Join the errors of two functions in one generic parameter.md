---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, generics, errors]
ids: []
depends-on: []
---

# Join the errors of two functions in one generic parameter

Two functions given to the same generic function must fail with exactly the same errors:

```fa
function both = <Failure>(
	find: () throws Failure => Integer
	make: () throws Failure => Integer
): Integer throws Failure => try find() + try make()

both(read, write) -- error: GN014, when `read` fails with A, and `write` with A | B
```

The caller can write `both<A | B>(read, write)`, if it also writes the other parameters. Or the function takes two parameters, `First` and `Second`, and throws `First | Second`. For ordinary values, a common type would hide a mistake, such as a text among numbers. For errors, the union is always what the caller wants: a function that fails with A can stand where A or B is expected.

## Acceptance

- Such a parameter is the union of the errors of the functions, and `Never` when none of them fails.
- `GN014` stays for the parameters that are not only used after `throws`.
