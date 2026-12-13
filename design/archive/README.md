# Archive

Historical design records, kept because code comments and older records refer to them. **Not current**: don't take them as the specification or as open work. The specification is `documentation/`; arbitrations are `design/decisions.md`; open work is `design/todo.md`.

| File | What it was |
|---|---|
| [decisions-2026-12-13.md](decisions-2026-12-13.md) | Full record before the [thematic register](../decisions.md), including former headings and task names cited by code and reviews |
| [2026-12-13/](2026-12-13/) | Earlier component designs, queue and parser plan. Use the [architecture](../compiler-architecture.md) and [current queue](../todo.md) for active work. |
| `implementation/` | The implementation briefs of November 2026 (values and control flow, types/functions/collections, advanced features); the diagnostic code tables still name them as their owners |
| `spec-review.md` | The specification review of 2026-11-01 |
| `llvm-backend-plan.md` | The plan of the LLVM backend after its proof of concept (2026-11-06); `compilation-with-llvm.md` is the current design |
| `async-spike.md` | The LLVM coroutine spike (`benchmarks/async/`, `packages/codegen-llvm/examples/coroutines/`) |
| `minimalism-audit.md` | Fa against Goose on Goose's suite, 2026-11-15 |
| `native-goose-performance.md`, `native-goose-*.json` | The native performance report against Goose and its measurement series (November 2026, partly in French) |
| `lead-handover-2026-11-17.md` | The first lead's handover; the current instructions are `design/agents/` |

A record moves here when a newer one supersedes it and something still points to it; a record nothing points to is deleted (git keeps it).
