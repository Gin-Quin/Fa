---
status: done
priority: P2
milestone: alpha
area: Documentation
tags: [documentation, level-1, design]
ids: []
---

# Review the level 1 implementation notes

## Acceptance

Compare the documentation and component designs with the active checker, IR and engines. Mark hardware layouts, package behavior and later language features at the level where they can be checked.

## Result

`ecc3553b9` · `1254da2cc` · `d43277a7e` · `6aa98871d`

The [checker](../checker.md#5-level-1), [lowering](../lowering.md), [IR](../intermediate-representation.md) and [JavaScript](../javascript-output.md) designs now describe the same programs. The documentation identifies the limits of the active engines and the later ownership and native work. The previous notes are available at `1d244fab3`. Formatting, website type checks, snippets, articles and the production build passed.
