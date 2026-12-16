---
status: backlog
priority: P2
milestone: alpha
area: Types
tags: [types, defaults, javascript]
---

# Preserve field defaults through Partial

[Partial](../../documentation/types/type-functions.md#partialobjecttype) makes the fields optional and preserves their defaults. In the [integer example](Include%20omitted%20field%20defaults%20in%20module%20initialization.md#integer-default), replace the construction with the following.

```fa
let data: Partial<Holder> = {}
```

On `bdea60c47` Bun prints `{ item = none }`. Expect `initialize` then `{ item = 37 }`. Check that giving `item = none` explicitly still prints only `{ item = none }`. The object checker needs to select the original default so the construction and its initialization dependencies agree.
