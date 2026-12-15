#!/usr/bin/env bash
# Linux: run scripts/test-static-llvm.sh from the repository root with LLVM 18
# configured as in README.md and the development libraries listed in
# packages/codegen-llvm/build.rs installed or on LIBRARY_PATH.
set -euo pipefail
: "${LLVM_SYS_181_PREFIX:?Set LLVM_SYS_181_PREFIX to the LLVM 18 prefix}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/static-llvm}"
# Pin the runnable target so Cargo's configured default cannot change the output path.
host=$(rustc --print host-tuple)
FA_LLVM_LINK=static cargo build --locked -p fa --release --target "$host"

fail() {
	echo "$1" >&2
	exit 1
}

release=$(realpath "$CARGO_TARGET_DIR/$host/release")
scratch=$(mktemp -d "$release/check.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
cd "$scratch"
export FA_CACHE="$scratch/cache"
for binary in fa fa-native; do
	libraries=$(ldd -v "$release/$binary")
	[[ $'\n'$libraries != *$'\n\tlibLLVM'* ]] || fail "$binary depends on shared LLVM"
	[[ $libraries$'\n' != *$' => not found\n'* ]] || fail "$binary has missing shared libraries"
	"$LLVM_SYS_181_PREFIX/bin/llvm-nm" -C --defined-only "$release/$binary" > "$binary.symbols"
	grep -E ' [Tt] main$' "$binary.symbols" >/dev/null || fail "Missing main in $binary (stripped?)"
done
grep -E ' [Tt] LLVMOrcCreateLLJIT$' fa-native.symbols >/dev/null || fail "Missing LLJIT in fa-native"
grep -E ' [Tt] llvm::' fa-native.symbols >/dev/null || fail "Missing LLVM in fa-native"
# Even without a shared library, archive members can bring in LLVM initializers.
if grep -E '(^|[^[:alnum:]_])(llvm|fa_codegen_llvm|inkwell|llvm_sys)::| [[:alpha:]] _?LLVM[A-Z][[:alnum:]_]*$' fa.symbols > matches; then
	head matches >&2
	fail "The public command contains LLVM symbols"
else
	[[ $? == 1 ]] || fail "Cannot inspect fa symbols"
fi

# Check the public command with no helper beside it or on PATH.
cp "$release/fa" .
echo 'console.log("hello")' > main.fa
PATH="$PWD" ./fa version
PATH="$PWD" ./fa check main.fa
if PATH="$PWD" ./fa run --target=native main.fa 2> missing; then
	fail "Native execution succeeded without fa-native"
fi
grep -F 'error[CLI009]' missing >/dev/null || fail "Expected CLI009 without fa-native"

cp "$release/fa-native" .
echo hello > expected
FA_JIT=1 FA_JIT_TRACE=1 ./fa run --target=native main.fa > actual 2> trace || { cat trace >&2; exit 1; }
cat trace >&2
grep -q '^jit: loaded 1 object in ' trace || fail "Expected the native JIT to load one object"
diff -u expected actual
FA_JIT=0 ./fa run --target=native main.fa > actual
diff -u expected actual
./fa build main.fa --target=native
./build/native/main > actual
diff -u expected actual
./fa build main.fa --target=wasm
printf '\0asm' | cmp -n 4 - build/wasm/main.wasm || fail "Invalid WebAssembly header"
test -s build/wasm/main.mjs || fail "Missing or empty WebAssembly loader"
