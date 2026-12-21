---
status: done
priority: P3
milestone: alpha
area: Tooling
tags: [tooling, javascript, tests, formatting]
ids: []
---

# Keep JavaScript output fixtures out of source formatting

The repository-wide `bun fmt --check` reported 58 generated expectations on 21 December. [Generator tests](../../packages/codegen-js/tests/golden.rs) compare those files byte for byte.

## Acceptance

- Scope the formatting configuration so `packages/codegen-js/tests/programs/` keeps its generated text and handwritten sources still get checked.
- Run `bun fmt --check` and `cargo test -p fa-codegen-js --test golden`. Verify that no expected JavaScript changed.

## Result

`40dea1f9f`

`bun fmt` and `bun fmt --check` leave the [generated JavaScript](../../packages/codegen-js/tests/programs/) untouched. The two golden tests pass. A deliberately misformatted source file still failed the formatting check.
