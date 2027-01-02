---
status: backlog
priority: P2
milestone: next
area: Language
tags: [language, concurrency, performance, native]
ids: []
depends-on: []
---

# Share the cores between parallel loops inside one another

A [`for parallel` inside another one](../../documentation/advanced/concurrency.md#1-parallel-iterations) runs on the thread of its iteration. This is simple, and two levels of threads never compete. But it wastes the cores as soon as the outer loop has few iterations left: the compiler in Fa checks 20 programs at the same time, and each of them parses its files, validates and follows the loans in parallel. When one long program remains, seven threads of eight sleep.

An experiment of 2027-01-02 gave the free cores to the inner loops. On a processor with 4 cores and 8 threads, after the edit of one body:

| Command | Today | With the free cores |
| --- | ---: | ---: |
| `fa check checker` | 2.12 s | 1.75 s |
| `fa check fa` | 3.1 to 3.5 s | 2.45 to 2.98 s |

The processor time grows by about a third, partly because two threads share a core.

## To decide

- **Keep the rule.** A program that wants more puts its work in one flat list.
- **Give the free cores to the inner loops** (recommended). The result doesn't change, since an iteration can't see the thread that runs it. An iteration that waits for another one, through a lock or a channel, already needs a loop with enough `threads`: the same rule would hold for inner loops.

## Acceptance

- The pages on [parallel loops](../../documentation/advanced/concurrency.md#1-parallel-iterations) say which threads an inner loop gets.
- One outer iteration that holds a loop of 1,000 uses all the cores, and eight outer ones never start more threads than the cores.
