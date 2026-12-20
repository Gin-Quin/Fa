#!/bin/bash
# usage: run.sh <file.fa> [base]   — runs a program on every engine and compares with Bun
export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$HOME/.local/bin:$PATH" LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18" LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
folder=/home/castor/benches/fa/native-leftovers
file=$(realpath "$1")
name=$(basename "$file" .fa)
if [ "$2" = base ]; then
	fa=$folder/target/base/target/debug/fa; build=$folder/target/base/target/release/examples/build; out=$folder/target/tmp/review-1/base-$name
else
	fa=$folder/target/debug/fa; build=$folder/target/debug/examples/build; out=$folder/target/tmp/review-1/$name
fi
mkdir -p "$out"
limit() { (ulimit -v 2000000; taskset -c 0-6 timeout 60 "$@"); }
limit $fa check "$file" > "$out/check.txt" 2>&1 || { echo "REFUSED by fa check:"; head -12 "$out/check.txt"; exit 1; }
limit $fa run "$file" > "$out/bun.txt" 2>&1; echo "bun: exit $?"
cat "$out/bun.txt"
compare() { # label, exit code
	if cmp -s "$out/bun.txt" "$out/$1.txt"; then echo "$1: exit $2, same as Bun"; else echo "$1: exit $2, DIFFERS:"; diff "$out/bun.txt" "$out/$1.txt" | head -${LINES_SHOWN:-15}; fi
}
if [ -x "$fa-native" ] || [ "$2" != base ]; then
	limit $fa run --target=native "$file" > "$out/jit.txt" 2>&1; compare jit $?
	FA_JIT=0 limit $fa run --target=native "$file" > "$out/nojit.txt" 2>&1; compare nojit $?
fi
for target in native wasm native-freestanding; do
	for level in -O0 -O3; do
		label=$target$level
		limit $build "$file" --target=$target $level --leak-check --output="$out/$label" --run > "$out/$label.txt" 2>&1; compare $label $?
	done
done
