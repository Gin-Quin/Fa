---
status: blocked
priority: P1
milestone: alpha
area: Types
tags: [types, functions, defaults, checks, recursion, tests]
---

# Resolve forward function references in object field defaults

```fa
type Right = { next: Left?, function inc = (x: Integer) => x + 1 }
type Left = { next: Right?, answer = Right.inc(41) }
```

[Functions declared inside a type](../../documentation/functions/defining-functions.md) are available in either declaration order. On `723e1a46f`, the checker reports `E-OBJ-5` for `Right.inc` in the order shown. Put `Left` first and the same call passes. This holds standalone and on both package paths, including with a written return type or field type.

Require both forms to pass. Check a default storing the function itself, with and without a field annotation. Pass `"41"` instead of `41` and require `E-TYPE-1` on the argument in either order. Keep genuine missing names and circular inference errors. Check the referent and the inferred result in subsequent calls.

Resolving a reference may require a signature before its body can be checked. Test [methods using the enclosing types](Check%20member%20bodies%20against%20complete%20recursive%20types.md) together with this change. Making the method visible must preserve every check on the completed types.
