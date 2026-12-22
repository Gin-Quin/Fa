---
status: done
priority: P3
milestone: alpha
area: Documentation
tags: [documentation, level-2, design, tests]
ids: []
---

# Review level 2 diagnostics and implementation notes

## Acceptance

Compare active examples with the documentation and compiler designs. Review remaining level refusals, update the corresponding implementation notes and verify the site and both execution engines.

## Result

`37f1a962e` · `fd8dd3234` · `d590f75cc` · `f738c0b55` · `ae18cae15` · `7b0194148` · `d9db26b02` · `295bab46f` · `44d5e823d` · `be9d0076b` · `c80b1dbe7`

The [checker design](../checker.md#7-level-2) records name lookup, specialization, method dispatch, patterns, calls and tables. The [driver](../driver.md#project-compilation) describes project discovery and the commands available on Bun. The [getting-started tests](../../packages/cli/tests/command/guides.rs) build and run the packages in the guides.

[Later-level cases](../../packages/checker/tests/cases/later-levels/) cover namespace members, standard aliases and destructors. The [legacy check](../../packages/checker/tests/robustness.rs) requires a program or an error on both target layouts. The website passed formatting, type checks, snippets, article checks and the production build. See the [verification record](../journal.md#level-2-complete).
