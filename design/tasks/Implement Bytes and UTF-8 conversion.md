---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, strings, bytes]
ids: []
---

# Implement Bytes and UTF-8 conversion

## Acceptance

Distinguish a fixed byte sequence from an array. Test copies, mutation, indexing, ranges, iteration and the conversion to and from UTF-8, including ill-formed sequences and the first faulty byte.

## Result

`bcbc416ca` · `c01a7fcb3` · `04ff3ee19` · `250effc29`

[Byte sequences](../../conformance/level-1/bytes/) have their own IR type. Only the initialized bytes cross conversions to and from arrays. UTF-8 encoding replaces unpaired surrogates. Strict decoding reports the byte position in `Utf8Error`. Lossy decoding replaces malformed subsequences. Both preserve the initial byte order mark.
