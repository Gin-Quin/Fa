#!/usr/bin/env bash
# The IR oracle of the whole-program pipeline (design/resolved-forms.md §7.1):
#
#   scripts/ir-oracle.sh <directory>
#       builds the compiler once (release) and writes the LLVM IR of every
#       input of scripts/ir-oracle-inputs.txt into the empty <directory>, as
#       <benchmark>.ll; compare two such directories with `diff -r` or:
#   scripts/ir-oracle.sh --compare <before> <after>
#       prints each file that differs and the first function that differs in
#       it, and exits 1 if any does (0 if the directories are identical).
#
# Every option that changes the IR is written in `options` below. The leak
# check stays off and each program chooses its asynchronous runtime: the
# defaults of the build example, which have no explicit spelling.
set -euo pipefail

repository=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
manifest="$repository/scripts/ir-oracle-inputs.txt"
options=(-O0 --overflow-checks=true --target=native --emit-ir)

fail() {
	echo "ir-oracle: $*" >&2
	exit 2
}

# The name of the function around line $2 of the IR file $1, or the line
# itself when it is outside every function (a global, a declaration).
function_at() {
	awk -v target="$2" '
		NR == target {
			print (name != "" ? name : "outside functions: " $0)
			exit
		}
		/^define / { name = $0; sub(/^[^@]*@/, "", name); sub(/\(.*/, "", name) }
		/^}/ { name = "" }
		END { if (NR < target) print "the end of the file" }
	' "$1"
}

compare() {
	local before=$1 after=$2 differs=0 file line
	[[ -d $before && -d $after ]] || fail "--compare needs two directories"
	while IFS= read -r file; do
		if [[ ! -f $before/$file ]]; then
			echo "$file: only in $after"
		elif [[ ! -f $after/$file ]]; then
			echo "$file: only in $before"
		elif ! cmp -s "$before/$file" "$after/$file"; then
			line=$({ cmp "$before/$file" "$after/$file" 2>&1 || true; } | sed -n 's/.*line \([0-9]*\).*/\1/p')
			if [[ -n $line ]]; then
				echo "$file: $(function_at "$before/$file" "$line")"
			else # one file is the beginning of the other
				echo "$file: $(function_at "$after/$file" $(($(wc -l <"$before/$file") + 1)))"
			fi
		else
			continue
		fi
		differs=1
	done < <({ (cd "$before" && find . -type f -printf '%P\n') && (cd "$after" && find . -type f -printf '%P\n'); } | sort -u)
	exit "$differs"
}

# The paths of the manifest: `inputs` are compiled, `refused` must be refused.
read_manifest() {
	local kind path reason
	inputs=()
	refused=()
	while read -r kind path reason; do
		case $kind in
		'' | '#'*) continue ;;
		refused)
			[[ -n $reason ]] || fail "$manifest: \`refused $path\` needs its reason"
			refused+=("$path")
			;;
		*)
			[[ -z $path ]] || fail "$manifest: one path per line, or \`refused <path> <reason>\`"
			inputs+=("$kind")
			;;
		esac
	done <"$manifest"
	for path in "${inputs[@]}" "${refused[@]}"; do
		[[ -f $repository/$path ]] || fail "$manifest lists $path, which does not exist"
	done
	while IFS= read -r path; do
		printf '%s\n' "${inputs[@]}" "${refused[@]}" | grep -qxF "$path" ||
			fail "$path is not in $manifest: add it as an input, or as \`refused <path> <reason>\`"
	done < <(git -C "$repository" ls-files --cached --others --exclude-standard 'benchmarks/*main.fa')
}

build_compiler() {
	export LLVM_SYS_181_PREFIX="${LLVM_SYS_181_PREFIX:-$HOME/.local/llvm18/usr/lib/llvm-18}"
	export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
	[[ -d $LLVM_SYS_181_PREFIX ]] || fail "no LLVM 18 at $LLVM_SYS_181_PREFIX: run scripts/setup-llvm.sh"
	(cd "$repository" && cargo build --quiet --release -p fa-codegen-llvm --example build) ||
		fail "the compiler does not build"
	compiler="${CARGO_TARGET_DIR:-$repository/target}/release/examples/build"
	echo "ir-oracle: $compiler (commit $(git -C "$repository" describe --always --dirty), ${options[*]})"
}

write_ir() {
	local output=$1 path name
	read_manifest
	mkdir -p "$output"
	[[ -z $(ls -A "$output") ]] || fail "$output is not empty"
	build_compiler
	scratch=$(mktemp -d)
	trap 'rm -rf "$scratch"' EXIT
	for path in "${inputs[@]}"; do
		name=${path#benchmarks/}
		name=${name%/main.fa}
		"$compiler" "$repository/$path" "${options[@]}" --output="$scratch/$name" >/dev/null ||
			fail "$path does not compile: fix it, or list it as \`refused <path> <reason>\`"
		mkdir -p "$(dirname "$output/$name")"
		mv "$scratch/$name/main.ll" "$output/$name.ll"
	done
	for path in "${refused[@]}"; do
		if "$compiler" "$repository/$path" "${options[@]}" --output="$scratch/refused" >/dev/null 2>&1; then
			fail "$path compiles now: move it from \`refused\` to the inputs of $manifest"
		fi
	done
	echo "ir-oracle: ${#inputs[@]} files written to $output, ${#refused[@]} refused as listed"
}

case ${1:-} in
--compare)
	[[ $# -eq 3 ]] || fail "usage: scripts/ir-oracle.sh --compare <before> <after>"
	compare "$2" "$3"
	;;
'' | -*) fail "usage: scripts/ir-oracle.sh <empty directory> | --compare <before> <after>" ;;
*)
	[[ $# -eq 1 ]] || fail "usage: scripts/ir-oracle.sh <empty directory>"
	write_ir "$1"
	;;
esac
