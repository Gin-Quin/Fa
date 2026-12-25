---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-3, ownership, ir, tests]
ids: []
depends-on:
  - "[[Analyze copies and moves in the IR]]"
---

# Run destructors on each scope exit

## Acceptance

- Check [`destroy` declarations](../../documentation/advanced/foreign-code.md#releasing-c-resources) and bind the destructor of the written type. Insert cleanup according to [value lifetimes](../../documentation/advanced/memory-management.md#lifetimes-and-destruction).
- Compare destruction order for temporaries, replaced values, collections and module values. Exercise fallthrough, return, failure, handlers, `break` and `continue`. Check conditional and partial moves for missed or repeated destruction.

## Result

The [cleanup](../lowering.md#5-ownership) follows the decisions of the ownership pass. A local is registered once and destroyed at each exit where it still owns a value.

| Acceptance | Programs |
| --- | --- |
| Destructor of the written type | [Signature](../../conformance/level-3/destroy/signature.foreign.fa) · [adapter](../../conformance/level-3/destroy/adapter.foreign.fa) · [file kind](../../conformance/level-3/destroy/wrong-file.fa) |
| Order | [Scopes](../../conformance/level-3/destroy/order.foreign.fa) · [temporaries](../../conformance/level-3/destroy/temporary.foreign.fa) · [replaced values](../../conformance/level-3/destroy/reassign.foreign.fa) · [arrays](../../conformance/level-3/destroy/array.foreign.fa) · [module values](../../conformance/modules/level-3/cleanup/main.fa) |
| Exits | [Early exits](../../conformance/level-3/destroy/early.foreign.fa) · [errors](../../conformance/level-3/destroy/errors.foreign.fa) · [loops](../../conformance/level-3/destroy/loops.foreign.fa) |
| Moves | [Conditional](../../conformance/level-3/destroy/conditional.foreign.fa) · [partial](../../conformance/level-3/destroy/partial.foreign.fa) · [narrower type](../../conformance/level-3/destroy/projection.foreign.fa) |
