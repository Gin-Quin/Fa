# Installation

:::caution
Fa is experimental and built from source. The compiler and command-line tools work today, but expect bugs and breaking changes. Known bugs include incorrect execution and memory-safety issues in some combinations of references, tasks and reactivity. UI [components](/advanced/components) and their renderers are not implemented yet.
:::

## Building from source

Install [Rust](https://rustup.rs) to build the compiler. Install [Bun](https://bun.sh) to run programs with the default target, run tests and use development mode. Node.js is needed only to run the Node.js output; LLVM is optional for JavaScript targets.

```bash
git clone https://github.com/Gin-Quin/Fa.git
cd Fa
cargo build -p fa --release
export PATH="$PWD/target/release:$PATH"
```

This builds the `fa` command and its `fa-native` companion. Without LLVM configured at build time, the toolchain supports the JavaScript targets (`bun`, `node` and `web`); native and WebAssembly compilation need the additional setup below. Keep `fa-native` next to `fa` or on the `PATH` when using those targets.

The website's dependencies are separate: contributors building the documentation site can run `just install` from the repository root (requires [just](https://just.systems)). They are not needed to build the compiler.

## Your first file

Create a standalone program, check it and run it:

```bash
echo 'console.log("Hello, World!")' > hello.fa
fa check hello.fa
fa run hello.fa
```

`fa run` compiles the file to JavaScript and runs it with Bun, which a source build finds on the `PATH` or in `~/.bun/bin`. In a bundled installation, keep `bin` and `libexec` together when moving Fa. Only `bin` belongs on the `PATH`. Fa uses the Bun, `fa-native` and LLVM tools in `libexec`. Arguments after the file go to the program: `fa run hello.fa Ada`.

To build JavaScript for Node.js or the browser:

```bash
fa build hello.fa --target=node
node build/node/main.js
fa build hello.fa --target=web
```

The browser output is an ES module at `build/web/main.js`; load it from an HTML page with `<script type="module" src="./build/web/main.js"></script>`. Available standard-library operations vary by target: browser programs cannot access local files or TCP sockets.

See [hello world](/guides/hello-world) for functions, arguments, packages and tests.

## Native and WebAssembly targets

These targets require LLVM 18 and lld. On Debian or Ubuntu, the repository's setup script downloads and extracts them into `~/.local/llvm18`, without root access (the LLVM 18 packages must be available from your configured apt repositories):

```bash
scripts/setup-llvm.sh
export LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18"
export LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cargo build -p fa --release
```

The library path above is for the script's Linux x86-64 installation. For another installation, point `LLVM_SYS_181_PREFIX` at its LLVM 18 prefix and ensure its shared libraries are discoverable. The build also needs a C++ compiler and `ar`; linking native executables uses a C compiler (`cc` by default).

Set `LLVM_SYS_181_PREFIX` **before building**; installing LLVM after a build does not enable its backend until you rebuild. Keep the environment settings in your shell profile for later builds and runs.

```bash
fa run --target=native hello.fa
fa build hello.fa --target=native
fa build hello.fa --target=wasm
```

Native builds write `build/native/main` on Linux. WebAssembly builds write `build/wasm/main.wasm` and its JavaScript loader, `build/wasm/main.mjs`. See [packages](/architecture/packages) for target configuration and cross-compilation.

## Editor support

The language server provides syntax and type diagnostics, hover information, go-to-definition, completion, document symbols, folding, semantic highlighting, selection ranges and formatting. Build it with:

```bash
cargo build -p fa-language-server --release
```

Point your editor's LSP client at `target/release/fa-language-server` for files with the `.fa` extension. The README in `packages/language-server` contains configuration examples for VS Code, Neovim and Helix.

## Commands

Run `fa help <command>` for the options supported by your build.

| Command | What it does |
| --- | --- |
| `fa check [<file.fa> \| <package>]` | check syntax, types, effects and references without producing output |
| `fa run [<file.fa> \| <package>]` | compile and run on Bun by default; `--target=native` uses LLVM |
| `fa build [<file.fa> \| <package>]` | compile to `build/<target>/`; select a target with `--target=bun\|node\|web\|native\|native-freestanding\|wasm` |
| `fa new package <name>` | scaffold a [package](/architecture/packages) |
| `fa new workspace [<name>]` | scaffold a [workspace](/architecture/workspaces) |
| `fa develop [<package>]` | run on Bun with [hot reloading](/architecture/hot-reloading) or restart after edits |
| `fa test [<package>]` | run the [tests](/architecture/testing); supports `--watch` and `--target=bun\|native\|wasm`; coverage is not available yet |
| `fa format [<files or folders>...]` | format source files; `--check` reports files needing formatting |
| `fa preview [<package>]` | run the built application |
| `fa update [<key>...]` | re-resolve the locked [dependencies](/architecture/dependencies) |
| `fa bind header.h --output file.foreign.fa` | generate a [foreign file](/advanced/foreign-code) from a C header |

Without a file or package argument, commands use the current package. In a workspace, applicable commands operate on every package unless you name one.
