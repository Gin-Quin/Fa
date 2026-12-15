#!/usr/bin/env -S -i PATH=/usr/bin:/bin LC_ALL=C bash
# Run on a clean host with the trusted archive. See scripts/packaging.md.
set -euo pipefail
source scripts/package.sh
[[ $# == 1 ]] || fail "Usage: $0 ARCHIVE"
for tool in fa fa-native bun node llvm-config ld.lld wasm-ld llvm-ar llvm-objcopy; do
	if command -v "$tool" >/dev/null; then fail "Expected a host without $tool"; fi
done

scratch=$(mktemp -d /tmp/fa.XXXXXXXX)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch/home" TMPDIR="$scratch/tmp"
mkdir "$HOME" "$TMPDIR" "$scratch/commands"
scripts/package.sh install "$1" "$scratch/initial"
root="$HOME/Fa moved"
mv "$scratch/initial" "$root"
[[ -z $(find "$root/bin" -mindepth 1 ! -path "$root/bin/fa" -print -quit) ]] ||
	fail "Expected only bin/fa"
(cd "$root" && check_dependencies "$root" bin/fa libexec/* lib/*)
cp -R packages/cli/tests/c-library "$scratch/"
cd "$scratch"
export PATH="$root/bin:$PATH"
fa version
fa new package sample
cd sample
fa check .
hello='Hello, World!'
greet() {
	"$@" > actual || fail "$* failed"
	[[ $(<actual) == "$hello" ]] || fail "$* printed: $(<actual)"
}
greet fa run .
for target in '' --target=native --target=wasm; do
	fa test . ${target:+"$target"} > tests 2>&1 || { cat tests >&2; exit 1; }
	[[ $(<tests) == *$'\n1 passed, 0 failed' ]] || fail "$target tests: $(<tests)"
done

# Follow the public command through a symlink with no private tools beside it.
ln -s "$root/bin/fa" "$scratch/commands/fa"
export PATH="$scratch/commands:/usr/bin:/bin"
(FA_JIT=1 FA_JIT_TRACE=1 greet fa run --target=native .) 2> jit || { cat jit >&2; exit 1; }
[[ $(<jit) == *'jit: loaded '* ]] || fail "Expected a JIT load: $(<jit)"

# glibc records each executable and the library loaded by GCC's linker alias.
build() {
	rm -f "$scratch"/loader.*
	LD_DEBUG=libs LD_DEBUG_OUTPUT="$scratch/loader" fa build "$@"
	trace=$(cat "$scratch"/loader.*)
}
used() {
	[[ $trace == *"transferring control: $root/libexec/$1"$'\n'* ]] ||
		fail "Expected $1 from $root/libexec during build"
}
hosted_build() {
	local file process
	build "$@" --target=native
	# The static library tools load LLVM too. Require both rows in GCC's linker process.
	for file in "$scratch"/loader.*; do
		process=$(<"$file")
		if [[ $process =~ "transferring control: $TMPDIR/"[^/]+/(real-ld|ld\.lld)$'\n' &&
			$process == *"calling init: $root/libexec/../lib/libLLVM-"* ]]; then
			return 0
		fi
	done
	fail "Expected GCC's linker alias to load the relocated LLVM library for $*"
}
hosted_build . -O3
used fa-native
greet ./build/native/main
build . --target=native-freestanding
used ld.lld
greet ./build/native-freestanding/main
build . --target=wasm
used wasm-ld
[[ -s build/wasm/main.wasm && -s build/wasm/main.mjs ]]
greet fa preview . --target=wasm
build . --target=web --minify=false
original=$(wc -c < build/web/main.js)
build . --target=web --minify=true
used bun
[[ -s build/web/main.js && $(wc -c < build/web/main.js) -lt $original ]] ||
	fail "Expected a smaller web build"

# Edit only once the initial program has run. Let the watcher reap its children.
FA_DEVELOP_RUNS=2 timeout 30 fa develop . |
	while IFS= read -r line; do
		echo "$line"
		if [[ $line == "$hello" ]]; then
			program=$(<application/main.fa)
			echo "${program/World/Reader}" > edited
			mv edited application/main.fa
		fi
	done > develop
[[ $(<develop) == "$hello"$'\n''Hello, Reader!' ]] || fail "Unexpected reload: $(<develop)"

# Exercise the archiver and object copier through a real library and both C consumers.
cd "$scratch/c-library"
for level in -O0 -O3; do
	output=${level#-}
	hosted_build farm "$level" --output="$output"
	used ld.lld
	used llvm-ar
	used llvm-objcopy
	for library in "$output"/native/libfarm.{a,so}; do
		cc -B "$root/libexec" -fuse-ld=lld -I "$output/native" main.c "$library" \
			-Wl,-rpath,"$PWD/$output/native" -lm -pthread -o consumer
		./consumer > actual
		[[ $(<actual) == "$(<expected.txt)" ]] || fail "$level $library: $(<actual)"
	done
done
echo "Relocated archive passed on the clean host"
