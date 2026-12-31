#!/bin/bash
# Builds the Fa compiler of `compiler/` with an earlier one, then with itself. See
# `compiler/README.md`.
#
#   scripts/bootstrap.sh [--seed <folder>] [--output <folder>]
#
# The seed is a folder that an earlier run made. Without one, the Rust compiler of `packages/` is
# built and starts the chain. Each stage is built from the same sources in a folder of its own, by the
# one before it: stage 1 comes from the seed, and stages 2 and 3 have to be the same, byte for byte.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
output=$root/build/bootstrap
seed=
while [ $# -gt 0 ]; do
	case $1 in
	--seed) seed=$(cd "$2" && pwd) && shift 2 ;;
	--output) mkdir -p "$2" && output=$(cd "$2" && pwd) && shift 2 ;;
	*) echo "bootstrap: unknown argument \`$1\`" >&2 && exit 2 ;;
	esac
done

say() { printf '%s  %s\n' "$(date +%H:%M:%S)" "$1"; }

revision=$(git -C "$root" rev-parse HEAD)
[ -z "$(git -C "$root" status --porcelain)" ] || revision="$revision with changes"

# What comes with every stage and is not written by it.
common=$output/common

# Builds a stage with the compiler that is given first.
make_stage() {
	local compiler=$1 stage=$output/$2
	rm -rf "$stage" "$stage.build"
	say "$2: built by ${compiler#"$output"/}"
	(cd "$root/compiler" && command time -f "$2: %e s, %M KB" -o "$stage.cost" \
		"$compiler" build fa --target=native --output="$stage.build")
	cat "$stage.cost"
	mkdir -p "$stage/bin"
	mv "$stage.build/native/fa" "$stage/bin/fa"
	rm -rf "$stage.build"
	cp -r "$common"/* "$stage/"
	echo "$revision" > "$stage/revision"
}

mkdir -p "$output"
if [ -n "$seed" ]; then
	"$root/scripts/sysroot.sh" --seed "$seed" "$common"
	say "seed: $(cat "$seed/revision")"
	first=$seed/bin/fa
else
	"$root/scripts/sysroot.sh" "$common"
	say "stage 0: the Rust compiler of $revision"
	cargo build --quiet --release --package fa --manifest-path "$root/Cargo.toml"
	first=${CARGO_TARGET_DIR:-$root/target}/release/fa
fi
make_stage "$first" stage1
make_stage "$output/stage1/bin/fa" stage2
make_stage "$output/stage2/bin/fa" stage3
if ! cmp "$output/stage2/bin/fa" "$output/stage3/bin/fa"; then
	say "stages 2 and 3 differ"
	exit 1
fi
rm -rf "$output/seed"
cp -r "$output/stage2" "$output/seed"
say "stages 2 and 3 are the same: the compiler builds itself, in $output/seed"
