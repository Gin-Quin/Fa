#!/bin/bash
# Writes in a folder what comes with a compiler written in Fa, beside its `bin/fa`: the standard
# library, the runtime of native programs, which stays in Rust, and the tools of LLVM.
#
#   scripts/sysroot.sh [--seed <folder>] <folder>
#
# The seed is the folder of another compiler: it gives the runtime and the tools without Rust.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
seed=
if [ "${1:-}" = --seed ]; then
	seed=$(cd "$2" && pwd)
	shift 2
fi
[ $# -eq 1 ] || { echo "sysroot: name one folder" >&2 && exit 2; }
mkdir -p "$1"
output=$(cd "$1" && pwd)

rm -rf "$output"/{libexec,lib,library}
mkdir -p "$output"/{libexec,lib,library/native}
if [ -n "$seed" ]; then
	cp -r "$seed"/{libexec,lib} "$output/"
	cp "$seed/library/native"/* "$output/library/native/"
else
	tools=$(dirname "$(rustc --print target-libdir)")/bin
	[ -x "$tools/llc" ] || rustup component add llvm-tools
	cp -r "$tools"/{opt,llc,rust-lld,gcc-ld} "$output/libexec/"
	cp -P "$(rustc --print sysroot)"/lib/libLLVM* "$output/lib/"
	for name in runtime checked-runtime; do
		features=program
		[ $name = runtime ] || features=program,checked
		built=${CARGO_TARGET_DIR:-$root/target}/native-$name
		cargo rustc --quiet --package fa-native-runtime --lib --profile native-runtime \
			--crate-type staticlib --features $features \
			--manifest-path "$root/Cargo.toml" --target-dir "$built"
		cp "$built/native-runtime/libfa_native_runtime.a" "$output/library/native/$name.a"
	done
	rustc -vV | sed -n 's/^host: //p' > "$output/library/native/target"
fi
cp -r "$root/packages/std/library" "$output/library/std"
