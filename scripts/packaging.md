# Package Fa for Linux x86-64

Run from the repository root on Ubuntu 26.04 x86-64. Use Rust 1.100.0
(`x86_64-unknown-linux-gnu`), the committed Cargo.lock, GCC and G++,
GNU binutils, tar, gzip, curl and the development packages for zlib, zstd,
libxml2 and tinfo. The [static build check](test-static-llvm.sh) builds and
tests the release pair before packaging. It uses `target/static-llvm` by
default. Set `CARGO_TARGET_DIR` to choose another build directory.

Use the [LLVM setup script](setup-llvm.sh) with Ubuntu's llvm-toolchain-18
packages at `1:18.1.8-20ubuntu8`. Use the standard glibc x64 Bun 1.4.5
(`1.4.5+a7733435c`, AVX2). The script checks the binary's SHA-256.
These commands keep all settings within a subshell.

```bash
(
  set -euo pipefail
  export FA_LLVM_ROOT="$PWD/target/llvm18"
  scripts/setup-llvm.sh
  export LLVM_SYS_181_PREFIX="$FA_LLVM_ROOT/usr/lib/llvm-18"
  export LD_LIBRARY_PATH="$FA_LLVM_ROOT/usr/lib/x86_64-linux-gnu"
  mkdir -p target/bun
  curl -fsSL https://registry.npmjs.org/@oven/bun-linux-x64/-/bun-linux-x64-1.4.5.tgz |
    tar -xz -C target/bun --strip-components=2 package/bin/bun
  export PATH="$PWD/target/bun:$PATH"
  scripts/tests/package.sh
  scripts/package.sh build target/dist
)
```

The build prints the archive path. Running it again replaces that archive.
The private LLVM tools need the packaged library via `$ORIGIN/../lib`.
The [LLVM](https://github.com/llvm/llvm-project/blob/llvmorg-18.1.8/llvm/LICENSE.TXT),
[lld](https://github.com/llvm/llvm-project/blob/llvmorg-18.1.8/lld/LICENSE.TXT)
and [Bun](https://github.com/oven-sh/bun/blob/bun-v1.4.5/LICENSE.md)
notices in `licenses/` here accompany the package copyright files,
Fa license and Unicode license in the archive.

## Install locally

Use this script with a trusted archive from the same revision. Supply a
new directory under an existing parent. Installation needs Bash, GNU
coreutils, find, tar, gzip and glibc `ldd -v`. It leaves shell settings untouched.

```bash
scripts/package.sh install target/dist/fa-0.1.0-linux-x86_64.tar.gz "$HOME/Fa alpha"
PATH="$HOME/Fa alpha/bin:$PATH" fa version
mv "$HOME/Fa alpha" "$HOME/Fa moved"
"$HOME/Fa moved/bin/fa" version
```

Move the whole directory together. Only `bin` goes on PATH. For a path
containing a colon, link `bin/fa` into a directory already on PATH.
See the [distribution decision](../design/decisions.md#compiler-distribution).
