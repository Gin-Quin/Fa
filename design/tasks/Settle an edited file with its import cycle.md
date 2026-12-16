---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, incremental, modules, recursion, checks]
depends-on: ["[[Propagate generic copy checks through import cycles]]"]
---

# Settle an edited file with its import cycle

Two files hold four generic functions that call each other in a ring, `left.first`, `right.second`, `left.third`, `right.fourth`. A third file passes a task to `left.first`. Add `let _kept = copy x` to `right.fourth` through [Session::update](../../packages/analyzer/src/program.rs), then remove it.

A fresh analysis reports `MEM003` at the call with the copy and nothing without it. On `a0bf80994` the reused session reports nothing after the copy is added: the edited file is analyzed alone against the old interfaces of its cycle, then left out when the cycle is analyzed again. Once the error is there, removing the copy keeps it for the rest of the session: `right.fourth` reads the requirement that `left.first` took from it, its interface is unchanged and nothing else is analyzed.

Settle an edited file with its unit when it reads itself through other files, and compare its final interface with the one before the edit before waking readers outside the cycle. One fresh walk of an edited cycle is an accepted cost.

A first attempt on 16 December settled the edited cycle from empty interfaces and was refused in review. Do not repeat these.

- Emptying the interfaces of a unit leaves the session's other records of its declarations in place. In [this package](../reviews/repros/alpha-edits/origin/), change `b()` to `b() + 1` in [a](../reviews/repros/alpha-edits/origin/library/a.fa). The [anonymous record](../reviews/repros/alpha-edits/origin/library/b.fa) has no `say` method and a fresh analysis reports `E-OBJ-5`. The attempt lost that error for the rest of the session. Take the least requirements from the [fixed point of the cycle](Propagate%20generic%20copy%20checks%20through%20import%20cycles.md) instead of emptying anything.
- A unit analyzed again in path order can end elsewhere than a standalone program analyzed from its entry, while rounds are bounded. Editing an unrelated file must not lose an error of a cycle that reads it.
- Analyzing the edited file can load a file it did not read before. With `z` used by `main` alone, add to `z` a call to a new sibling `a` that calls `z` with a wrong argument. The readers must be collected after that analysis, or the new cycle is never formed and its `E-TYPE-1` is lost.
- A file can leave its cycle. In [this package](../reviews/repros/alpha-edits/split/), replace [a](../reviews/repros/alpha-edits/split/library/a.fa) with [a version that no longer calls z](../reviews/repros/alpha-edits/split/a.edited). Its interface is unchanged, so `z` keeps the requirements of the old cycle on `a0bf80994`. Settle the former peers when the unit changes.
- An edit that changes no interface must not reach the pass that specializes key loops, which analyzes outside readers again and drops their `MOD015`. It must not walk every reader of a file outside any cycle either: 4,000 readers took an unchanged edit from 0.9 ms to 3.4 ms.
- A peer whose tree was evicted has only its interface. Resetting it analyzes an empty file. [Restore the tree](Restore%20evicted%20source%20trees%20before%20rechecking%20readers.md) first.
- A file analyzed again loses its [program diagnostics](Refresh%20program%20diagnostics%20after%20a%20module%20edit.md) until the package is assembled again. Settling a cycle extends this to every file of the cycle.

Adding a file whose name an existing file already looked up in vain still leaves that file with `E-DECL-1` on `a0bf80994`. Test a file that joins a cycle, one that leaves it, a new file, a self-reference, three files, two cycles sharing a file and a reader unit that is itself a cycle. Compare module, full span, code, message and interface hash with a fresh analysis, standalone and in a package.
