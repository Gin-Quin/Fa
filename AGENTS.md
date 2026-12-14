# Fa

If assigned a role, first read `design/agents/<role>.md` (orchestrator, architect (advisor), engineer, reviewer, performance-engineer, cleanup-architect). This file takes precedence.

- Resolve ambiguities with the requester before editing.
- Keep the implementation and review fixes minimal. Keep shared code in one package.
- Add tests for new behavior.
- Rust uses PascalCase for types and macros, snake_case for files, modules and functions, SCREAMING_SNAKE_CASE for constants. Group imports by standard library, dependencies, then local modules.
- Use PascalCase filenames for Svelte components and single-type TypeScript exports, camelCase for other files and folders.

## Project records

Link to records instead of copying them. Treat `design/reviews/` and `design/archive/` as historical.

- `documentation/` defines the language. Read the relevant `:::implementation` notes before coding.
- In `design/`, keep `compiler-architecture.md` and component designs current. Record only lasting choices that need a rationale in [decisions.md](design/decisions.md), one note per action in [tasks/](design/tasks/) and landings in `journal.md` (append only).
- Follow the [example formatting rules](documentation/README.md#formatting-code-examples) and [register new pages and articles](packages/website/README.md#how-it-works).

### Task notes

Use the action as the filename. Keep the expected behavior, reproductions and related reports for one problem together. Add new examples to the existing note. Create a separate note only for an independent problem. Set these frontmatter properties for the [Obsidian views](design/tasks.base) and CLI.

- `status` is `backlog`, `todo`, `blocked`, `done` or `abandoned`. Keep rejected ideas with a brief explanation.
- `priority` is `P1` (highest) through `P5`, or `Non classée` for unranked work.
- Set `milestone` to the earliest stage that needs the work. Use `alpha` for essentials to run programs correctly, `beta` for a nearly release-ready compiler, `release` for V1 readiness and `next` for future development. Schedule prerequisites no later than their dependents.
- Set `area` to the domain. List `tags` in YAML without `#`, main topic first. Include the lowercase domain and relevant tags like `javascript`, `native` or `tests`. Preserve existing `ids` as a list of strings.
- List direct prerequisites in `depends-on` as quoted Obsidian links, e.g. `depends-on: ["[[Enforce MEM004 as an error]]"]`. Omit the field when there are none. Update incoming links when merging or renaming notes.

### Task CLI

- `just tasks list --status todo --priority P1` lists matching notes with their paths, highest priority first.
- `just tasks list --milestone alpha` includes all alpha tasks, even those still in the backlog.
- `just tasks read --area Reactivity --tag javascript` prints the full Markdown of every match.
- Both accept any combination of `--status`, `--priority`, `--milestone`, `--tag` and `--area`. Repeat a filter for alternatives. Use `--priority "Non classée"` for unranked work.

## Validation

Follow the [test setup](README.md#testing-the-compiler). Before committing, run `cargo fmt --all`, `cargo clippy --workspace --all-targets` and `just test`. Assigned agents follow their role’s validation schedule. Fix failures before proceeding.

- JS, TS or Svelte — run `bun fmt`, then `bun run check && bun run check:snippets && bun run check:articles && bun run build` in `packages/website`.
- For JS runtime or analyzer boundary changes, run the [component checks](design/compiler-architecture.md#tests-by-component). String changes require the [full differential suite](packages/cli/tests/strings-differential/README.md) with LLVM enabled.
- Regenerate IR with `packages/codegen-llvm/runtime/generate.sh` after editing `fa_runtime.c`.

Start commit subjects with an emoji and use the present tense (~72 characters max). For CLI or UI changes, include manual checks in the PR and screenshots or logs for UI changes.
