---
status: backlog
priority: P2
milestone: beta
area: Compiler
tags: [compiler, incremental, driver, performance, blood]
ids: []
depends-on:
  - "[[Reuse compilation results across edits]]"
---

# Reuse compilation results between commands

A [driver session](../incremental-compilation.md) ends with the command. A second `fa check` starts cold even after a one-line edit. Let a new process reuse validated work from the previous one.

## Acceptance

- Record which checked bodies, lowered functions and native objects are worth keeping. Measure the cost of reading them. Use stable identities across processes and explain where the cache lives, who owns it and how to clear it.
- Compare fresh processes with clean builds after a private edit, a public signature change, a changed compile-time input, a removed module and a change of compiler, target or build options. Compare diagnostics, IR and program results.
- Treat missing, incompatible, incomplete or damaged records as misses. Exercise an interrupted write and two simultaneous builds. Keep executable objects out of caches supplied by an untrusted checkout.
- Extend the [incremental measurements](../incremental-compilation.md) with cold, unchanged and single-edit commands. Report elapsed time, work reused and disk space, with a bounded eviction policy.

[Blood · Incremental builds](https://github.com/anomalyco/blood/blob/dev/README.md)
