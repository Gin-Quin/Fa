---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, integration, strings, ir, interpreter, javascript]
ids: ["22a"]
---

# Integrate UTF-16 strings in the IR and engines

Review `3403aded6` and `4efdd9d2a` on `worktree-agent-a121d2f6cc52e110c`. Check [UTF-16 semantics](../../documentation/values/strings.md#strings-are-javascript-strings) in the IR, reference interpreter and JavaScript. Source operations follow separately.

## Acceptance

- Verify `length`, `unit_at`, `code_unit_at` and `code_point_at` at proven indices, including a supplementary character.
- Keep lone surrogates through concatenation. Replace them with U+FFFD at UTF-8 output. Check string memory limits and preserve array length and slice handling.
- Run `just test` after integration, including the new IR programs in both JavaScript styles.

## Result

`11201ef34`

Combined array and UTF-16 operations pass the IR, interpreter and JavaScript suites. The 777 tests include the common length and slice operations.
