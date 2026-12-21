---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, calls, errors, contracts]
ids: []
depends-on: ["[[Decide the level for default arguments]]"]
---

# Check named arguments and defaults on direct calls

## Acceptance

- Run a call with an omitted argument, an explicit override and a default that fails. Bind earlier parameters and prove the precondition after choosing each argument.
- Check evaluation order, duplicate names, unknown names and references to later parameters.

## Result

`81767b5ef`

[Written arguments](../../conformance/level-1/calls/order.fa) run once in source order. The caller fills omissions in parameter order, checks contracts and then calls the function. The first failing default stops the call.
