---
status: backlog
priority: Non classée
area: References
tags:
  - closures
  - collections
  - calls
  - references
---

# Enforce single use of captured iterators

**A local function reading an iterator of the code around it uses it at each call.**
`let chain = numbers.values().map(…)`, `function all = () => chain.toArray()`, then `all()` twice: Bun prints `[10, 20, 30]` then `[]`, native refuses the local as unsupported. An iterator is used once ([iterator consumption](../decisions.md#iterator-chains-are-single-use)), but the read in the closure doesn't consume the outer local (`check_consumed_read` skips an outer value): refuse the second call (the closure's captured iterators consumed at each call, as `refuse_reads_after_taking` does for taken values), or refuse the capture. Program: `design/reviews/repros/iterator-chains-agree/closure-reads-iterator.fa`. The rule misses three other paths, each accepted, spent on Bun and refused as unsupported natively (so no engine prints another result): a local of type `Iterator?` narrowed and read twice (`is_iterator_local` asks for `Iterator` only), an iterator in a field or a tuple item read twice, and a read before a call of a local function that reads it (`design/reviews/repros/iterator-chains-agree/review-1/optional-iterator.fa`, `design/reviews/repros/iterator-chains-agree/review-1/field-iterator.fa`, `design/reviews/repros/iterator-chains-agree/review-1/closure-after-read.fa`). And `typed.map<String>(…)` refused with `GN007` also gets a second, misleading `MEM002` (`review-1/read-once.fa:71`): the angle path of `generic_function_application` still walks the callee before `check_runtime_call` walks it again.

[References held across operations](../todo.md#References%20held%20across%20operations)
