---
status: done
priority: P1
milestone: alpha
area: Tests
tags: [tests, checks, cli]
---

# Check reproductions linked from task notes

[The citation test](../../packages/cli/tests/cited_reproductions.rs) finds literal repository paths. A task note can lose coverage when it turns such a path into a working Markdown link. In this alpha batch the links to [the pool and columnar comparison](../reviews/repros/comptime-is-kinds/pool-and-columnar.fa) and [the web yield case](../reviews/repros/inline-array/web-yield-liveness.fa) stopped registering. At `8dfc0000a` an independent check found 90 program or package entries reachable only through relative task links, including 14 already missed on `1a904fba1`.

Resolve relative reproduction links from the notes as well as existing literal citations. Check that the actual cited files exist. A member of a package should be checked in its package, even when the link points to a library or worker module. Keep standalone files, non-Fa artifacts, directory references and explicit refusal markers working. Avoid duplicate runs. Preserve all prior paths and expected diagnostics. Two older linked cases [narrowing](Allow%20optional%20reference%20reuse%20after%20narrowing.md) and [cross-file references](Publish%20cross-file%20reference%20invalidation%20facts.md) already have documented refusals that need the corresponding markers.

Resolve a complete local link or literal before testing whether its destination lies in the reproduction directory. Equivalent paths through `.`, `..` and escaped components must check the same program. Preserve the requirement that a path ending in a slash names a directory, even when the file without the slash is also cited. Do not treat a query parameter in an unrelated link as a citation.

Keep adjacent citations in prose and assignments such as `--input=` and `test_file=`. Only a paired angle destination may quote spaces. A comparison sign in text must leave the following citation visible. A query in a URL or reference definition owns its punctuation through the end of the destination. Check the same path inside such a query and again as a separate citation.
