---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, strings, methods]
ids: []
---

# Transform UTF-16 strings

## Acceptance

Run direct string operations on code units, including case conversion, trimming, padding, replacement, splitting and joining. Keep lone surrogates intact where required. Check allocation limits and argument evaluation once on both engines.

## Result

`a47344557` · `af295ae41`

[Source programs](../../conformance/level-1/strings/) cover code units, code points, grapheme clusters, Unicode case conversion, trimming, split, join, literal replacement, padding, repetition and UTF-8 length. Both engines preserve unpaired units through operations that copy them.
