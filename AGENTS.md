# Fa

## Code conventions

- Rust: `PascalCase` for types and macros, `snake_case` for files, modules and functions, `SCREAMING_SNAKE_CASE` for constants. Imports are grouped by standard library, external dependencies, then local modules.
- TypeScript / Svelte: `PascalCase` filenames for Svelte components and single-type TypeScript exports, `camelCase` for other files and folders.
- Commits: subjects start with an emoji and use the present tense (~72 characters max).

## Project records

- `documentation/` defines the language (including `:::implementation` notes). See [formatting code examples](documentation/README.md#formatting-code-examples) and [website page/article registration](packages/website/README.md#how-it-works).
- `design/` holds [compiler-architecture.md](design/compiler-architecture.md) (the pipeline, the rules of the rebuild and where it stands), component designs, [decisions.md](design/decisions.md), [tasks/](design/tasks/) and `journal.md`.
- `conformance/` holds the programs that every engine must run with the same result. See its [README](conformance/README.md).
- The previous implementation and its records are in the history up to commit `bdd0f5c22` (local branch `backup/main-2026-12-19`). Nothing returns from it without being read and simplified.

### Task notes

Task notes live in `design/tasks/` (one note per problem/action) and use YAML frontmatter for the [Obsidian views](design/tasks.base) and CLI:

- `status`: `backlog`, `todo`, `blocked`, `done` or `abandoned`.
- `priority`: `P1` (highest) through `P5`, or `Non classée` for unranked work.
- `milestone`: `alpha`, `beta`, `release` or `next`.
- `area`: domain name.
- `tags`: YAML list without `#`, main topic first (lowercase domain plus relevant tags such as `javascript`, `native`, `tests`).
- `ids`: list of strings (existing IDs).
- `depends-on`: optional list of quoted Obsidian links to direct prerequisites, e.g. `depends-on: ["[[Enforce MEM004 as an error]]"]`.

### Task CLI

- `just tasks list --status todo --priority P1` lists matching notes with their paths, highest priority first.
- `just tasks list --milestone alpha` includes all alpha tasks, even those still in the backlog.
- `just tasks read --area Reactivity --tag javascript` prints the full Markdown of every match.
- Both accept any combination of `--status`, `--priority`, `--milestone`, `--tag` and `--area`. Repeat a filter for alternatives. Use `--priority "Non classée"` for unranked work.

## Validation

See the [test setup](README.md#building-and-testing).

- Rust: `cargo fmt --all`, `cargo clippy --workspace --all-targets` and `just test`.
- JS, TS or Svelte: `bun fmt`, then `bun run check && bun run check:snippets && bun run check:articles && bun run build` in `packages/website`.
- Component checks: see [tests by component](design/compiler-architecture.md#tests-by-component).
