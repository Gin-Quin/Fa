---
status: backlog
priority: Non classée
area: Tasks
tags:
  - checks
  - concurrency
  - calls
  - tasks
---

# Resolve local providers inside started blocks

**A `start do` counts the calls its own `provide` serves as provided, so it is refused wherever a provided requirement can't go (sound false refusal, pre-existing; review 2 of detached-requirement-and-parameter, 2026-12-11).**
`start do { provide Logger = Logger { value = 7 }; await announce() }` is `CONC018` returned from its function and (since detached-requirement-and-parameter) given to a channel or a kept parameter, and `CONC017` moved into a detached `start`, with a fix that suggests what the block already does. Cause: `provided_calls` (`check/requirements.rs`, read in `check/tasks.rs` around the `start do` walk) counts every `RequirementArg::Provided`, its own block's `provide` included. Direction: count only a `provide` outside the started block; one change serves the three paths. `design/reviews/repros/detached-requirement-and-parameter/start-do-own-provide-kept.foreign.fa`, `start-do-own-provide-returned.foreign.fa`, `start-do-own-provide-detached.foreign.fa`.

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)
