# Installation

:::caution
Fa is in active development and there is no installer yet. The `fa` command-line tool described on this page is **not built yet**: today, the repository contains the parser, the codebase parser and a first version of the language server. Expect bugs and breaking changes until the first stable release.
:::

## Building from source

Fa's toolchain is written in Rust, and its documentation site uses [Bun](https://bun.sh). You will need both.

```bash
git clone https://github.com/Gin-Quin/Fa.git
cd Fa
just install
cargo build --workspace --release
```

The workspace currently builds these crates:

| Crate | Folder | What it is |
| --- | --- | --- |
| `fa-parser` | `packages/parser` | the parser, with a binary that prints the parsed tree of a file |
| `fa-codebase-parser` | `packages/codebase-parser` | resolves the files and folders of a codebase into modules |
| `fa-language-server` | `packages/language-server` | the language server: syntax errors, outline, folding and highlighting for now |

You can already parse a file:

```bash
cargo run -p fa-parser --release -- path/to/file.fa
```

## Your first file

Once the `fa` command exists, running a standalone file will look like this:

```bash
echo 'console.log("Hello, World!")' > hello.fa
fa run hello.fa
```

`fa run` compiles the file to JavaScript and runs it with Bun, which `fa` finds on the `PATH` or in `~/.bun/bin`: Bun is a dependency of the toolchain, also used by `fa test` and `fa develop` by default. Arguments after the file go to the program: `fa run hello.fa Ada`.

See [hello world](/guides/hello-world) for the next step.

## Editor support

Fa ships a language server. Today it reports syntax errors and provides the outline, folding, selection ranges and syntax highlighting of a file; type errors, hover, go-to-definition and completion come with the checker. Build it with:

```bash
cargo build -p fa-language-server --release
```

Point your editor's LSP client at the resulting binary, `target/release/fa-language-server`, for the files with the `.fa` extension. The README of `packages/language-server` shows how to configure VS Code, Neovim and Helix.

## Commands

These are the commands of the `fa` tool:

| Command | What it does |
| --- | --- |
| `fa run <file> [arguments...]` | run a standalone file, on Bun |
| `fa new package <name>` | scaffold a [package](/architecture/packages) |
| `fa new workspace` | scaffold a [workspace](/architecture/workspaces) |
| `fa develop` | start a development server with [hot reloading](/architecture/hot-reloading) |
| `fa test` | run the [tests](/architecture/testing) (`--watch`, `--coverage`, `--target=...`) |
| `fa check` | type-check without producing output |
| `fa format` | format every source file |
| `fa build` | compile for the configured targets (`--target=...` to pick one, including [another operating system](/architecture/packages#cross-compilation)), into `build/<target>/` |
| `fa preview` | run the compiled application |
| `fa update` | update the locked [dependencies](/architecture/dependencies) |
