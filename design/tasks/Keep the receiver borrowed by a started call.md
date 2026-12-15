---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, tasks, references, calls, checks]
---

# Keep the receiver borrowed by a started call

[Replace the pool](../reviews/repros/alpha-workers/started/start-receiver.fa) after `start pool.submit(work)` with a named function, or [let the started call outlive the pool](../reviews/repros/alpha-workers/started/start-escape.fa). Both pipelines accept both programs on `5fff5e1ba`. A temporary lambda instead of the name can hide this behind a separate `CONC018`.

Track [borrowed receivers](../../documentation/advanced/concurrency.md#tasks-and-references) as precisely as arguments. Refuse replacement with `REF013` and the escaping borrow with `CONC018`. Cover built-in and declared calls, grouping, optional access, aliases and disjoint fields. A call on one worker field should not block replacing a different worker field. Preserve shared-handle copies, ownership of detached starts and temporary checks. Distinguish the job returned by an admitted submission from a task still waiting to submit.
