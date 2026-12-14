# Archive

Historical design records, kept because code comments and older records refer to them. **Not current**: don't take them as the specification or as open work. The specification is `documentation/`; arbitrations are `design/decisions.md`; open work is in [task notes](../tasks/).

| File | What it was |
|---|---|
| [decisions-2026-12-13.md](decisions-2026-12-13.md) | Full record before the [thematic register](../decisions.md), including former headings and task names cited by code and reviews |
| [2026-12-13/](2026-12-13/) | Earlier component designs, queue and parser plan. Use the [architecture](../compiler-architecture.md) and [task views](../tasks.base) for active work. |
| `implementation/` | The implementation briefs of November 2026 (values and control flow, types/functions/collections, advanced features); the diagnostic code tables still name them as their owners |
| `spec-review.md` | The specification review of 2026-11-01 |
| `llvm-backend-plan.md` | The plan of the LLVM backend after its proof of concept (2026-11-06); `compilation-with-llvm.md` is the current design |
| `async-spike.md` | The LLVM coroutine spike (`benchmarks/async/`, `packages/codegen-llvm/examples/coroutines/`) |
| `minimalism-audit.md` | Fa against Goose on Goose's suite, 2026-11-15 |
| `native-goose-performance.md`, `native-goose-*.json` | The native performance report against Goose and its measurement series (November 2026, partly in French) |
| `lead-handover-2026-11-17.md` | The first lead's handover; the current instructions are `design/agents/` |

A record moves here when a newer one supersedes it and something still points to it; a record nothing points to is deleted (git keeps it).

## Ownership snapshots

The [WIP assessment](../reviews/ownership-wip-2026-11-15.md) maps P, F, R, W, H and G to the six snapshots under `refs/archive/wip/`. The [lead decisions](decisions-2026-12-13.md#lead-decisions-2026-11-15) answer its ten questions. Read a file with `git show refs/archive/wip/<name>:<path>`. The lead's triage reports from 2026-12-03 are in `/home/castor/fa-lead/reports/triage-wip-<name>.md`. Check them against the current branch before porting individual changes. The former ownership branch is stored at `refs/archive/feature/ownership`.
