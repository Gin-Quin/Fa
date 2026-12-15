# Installation

:::caution
Fa is experimental. The compiler and command-line tools work today, but expect bugs and breaking changes. Known bugs include incorrect execution and memory-safety issues in some combinations of references, tasks and reactivity. UI [components](/advanced/components) and their renderers are not implemented yet.
:::

## Installing the Linux x86-64 archive

The locally built archive includes Bun 1.4.5, `fa-native` and the LLVM 18 tools. You need no separate Rust, Bun or LLVM installation. Node.js is optional and only needed to run Node.js output.

The bundled Bun requires AVX2. We tested the archive on Ubuntu 26.04 x86-64 with these prerequisites.

- The installer uses Bash, GNU coreutils, find, tar, gzip and glibc’s `ldd -v`.
- Fa and its private tools use `libc6`, `libgcc-s1`, `libstdc++6`, `zlib1g`, `libzstd1`, `libtinfo6`, `libffi8`, `libedit2`, `libbsd0`, `libmd0` and `libxml2-16`.
- Linking hosted native executables requires GCC as `cc`, binutils and the glibc development files.

Use a trusted archive and `scripts/package.sh` from the same revision. From the repository root, install into a **new directory** under an existing parent. The installer checks the files and shared library versions before placing Fa there.

```bash
scripts/package.sh install target/dist/fa-0.1.0-linux-x86_64.tar.gz \
  "$HOME/Fa alpha"
"$HOME/Fa alpha/bin/fa" version
```

Keep `bin`, `libexec`, `lib` and `licenses` together. To try a different location, move the whole directory to an unused path. Add only its `bin` to the current shell’s `PATH`.

If the installation path contains a colon (`:`), skip the `export` below. Colons separate directories in `PATH` even inside quotes. Create a symbolic link named `fa` in a writable directory already on `PATH`. Point it to `$HOME/Fa alpha/bin/fa` at the original location or `$HOME/Fa moved/bin/fa` after the move.

```bash
mv "$HOME/Fa alpha" "$HOME/Fa moved"
export PATH="$HOME/Fa moved/bin:$PATH"
fa version
```

Both version checks should print `fa 0.1.0`. If you skip the move, use `$HOME/Fa alpha/bin` instead. Continue with [your first file](#your-first-file).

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

`fa run` compiles the file to JavaScript and runs it with Bun, which a source build finds on the `PATH` or in `~/.bun/bin`. The archive uses its own Bun. You should see `Hello, World!`. To verify the archive’s native tools too, [check the targets](#checking-the-targets). Arguments after the file go to the program: `fa run hello.fa Ada`.

To build JavaScript for Node.js or the browser:

```bash
fa build hello.fa --target=node
node build/node/main.js
fa build hello.fa --target=web
```

The browser output is an ES module at `build/web/main.js`; load it from an HTML page with `<script type="module" src="./build/web/main.js"></script>`. Available standard-library operations vary by target: browser programs cannot access local files or TCP sockets.

See [hello world](/guides/hello-world) for functions, arguments, packages and tests.

## Native and WebAssembly targets

If you installed the archive, skip to [checking the targets](#checking-the-targets).

**Source builds** require LLVM 18 and lld for these targets. On Debian or Ubuntu, the repository's setup script downloads and extracts them into `~/.local/llvm18`, without root access (the LLVM 18 packages must be available from your configured apt repositories):

```bash
scripts/setup-llvm.sh
export LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18"
export LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"\
"${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cargo build -p fa --release
```

The library path above is for the script's Linux x86-64 installation. For another installation, point `LLVM_SYS_181_PREFIX` at its LLVM 18 prefix and ensure its shared libraries are discoverable. The build also needs a C++ compiler and `ar`; linking native executables uses a C compiler (`cc` by default).

Set `LLVM_SYS_181_PREFIX` **before building**; installing LLVM after a build does not enable its backend until you rebuild. Use the same environment settings for later builds and runs.

### Checking the targets

Use the same `hello.fa` to check native execution, link a standalone executable and build WebAssembly. Both the native run and the executable should print `Hello, World!`.

```bash
fa run --target=native hello.fa
fa build hello.fa --target=native
./build/native/main
fa build hello.fa --target=wasm
```

Native builds write `build/native/main` on Linux. WebAssembly builds write `build/wasm/main.wasm` and its JavaScript loader, `build/wasm/main.mjs`. See [packages](/architecture/packages) for target configuration and cross-compilation.

## Editor support

The language server provides syntax and type diagnostics, hover information, go-to-definition, completion, document symbols, folding, semantic highlighting, selection ranges and formatting. The archive omits the language server. Build it from the repository root with Rust:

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
