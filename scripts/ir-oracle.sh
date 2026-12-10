#!/usr/bin/env bash
# The IR oracle of the whole-program pipeline (design/resolved-forms.md §7.1):
#
#   scripts/ir-oracle.sh <directory>
#       builds the compiler once (release) and writes the LLVM IR of every
#       input of scripts/ir-oracle-inputs.txt into the empty <directory>, as
#       <benchmark>.ll; compare two such directories with `diff -r` or:
#   scripts/ir-oracle.sh --compare <before> <after>
#       prints each file that differs and the first function that differs in
#       it, and exits 1 if any does, 0 if the directories are identical, 2 on
#       any error.
#
# Every option that changes the IR is written in `options` below. The leak
# check stays off and each program chooses its asynchronous runtime: the
# defaults of the build example, which have no explicit spelling.
# The environment: every `FA_*` variable is cleared, so two shells give the
# same IR. Those the compiler reads (`env::var` in `packages/codegen-llvm`,
# its build example and the analyzer) are FA_COMPRESSED_LINKS,
# FA_DEBUG_PACKED, FA_IMPORT_LIMIT, FA_JIT, FA_JIT_TRACE, FA_JS_RUNTIME,
# FA_KEEP_OBJECTS, FA_LLVM_LINK, FA_LLVM_MEMORY, FA_LTO, FA_NATIVE_TRIPLE,
# FA_SPLIT_TRACE, FA_TOP_LEVEL_PART and FA_WALKER_COUNTS_PER_UNIT. CC, CXX,
# PATH and HOME only choose the linker and the tools, which don't touch the IR.
set -euo pipefail

for name in $(compgen -e); do
	if [[ $name == FA_* ]]; then unset "$name"; fi
done
repository=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
manifest="$repository/scripts/ir-oracle-inputs.txt"
options=(-O0 --overflow-checks=true --target=native --emit-ir)

fail() {
	echo "ir-oracle: $*" >&2
	exit 2
}

# The name of the function around line $2 of the IR file $1. A blank or
# comment line between functions belongs to the function defined next; any
# other line outside the functions (a global, a declaration) is printed.
function_at() {
	awk -v target="$2" '
		function report(text) { print text; reported = 1; exit }
		/^define / { name = $0; sub(/^[^@]*@/, "", name); sub(/\(.*/, "", name); if (waiting) report(name) }
		waiting && !/^(;|$)/ { report("outside functions: " line) }
		NR == target {
			line = $0
			if (name != "") report(name)
			if (line !~ /^(;|$)/) report("outside functions: " line)
			waiting = 1
		}
		/^}/ { name = "" }
		END { if (!reported) print "outside functions: the end of the file" }
	' "$1"
}

# The first function that differs between the files $1 and $2: around the
# first differing line of $1, or, when one file is the beginning of the other,
# around the first extra line of the longer one.
first_difference() {
	local status=0 report lines_before lines_after
	report=$(cmp "$1" "$2" 2>&1) || status=$?
	case $status in
	0) return 0 ;;
	1) ;;
	*) fail "cannot compare $1 and $2: $report" ;;
	esac
	if [[ $report == *"EOF on"* ]]; then
		lines_before=$(wc -l <"$1") lines_after=$(wc -l <"$2")
		if ((lines_before > lines_after)); then
			function_at "$1" $((lines_after + 1))
		else
			function_at "$2" $((lines_before + 1))
		fi
	else
		function_at "$1" "$(sed -n 's/.*line \([0-9]*\).*/\1/p' <<<"$report")"
	fi
}

compare() {
	local before=$1 after=$2 differs=0 file files function
	[[ -d $before && -d $after ]] || fail "--compare needs two directories"
	files=$({ (cd "$before" && find . -type f -printf '%P\n') && (cd "$after" && find . -type f -printf '%P\n'); } | sort -u) ||
		fail "cannot list every file of $before and $after"
	while IFS= read -r file; do
		if [[ -z $file ]]; then
			continue
		elif [[ ! -f $before/$file ]]; then
			echo "$file: only in $after"
		elif [[ ! -f $after/$file ]]; then
			echo "$file: only in $before"
		else
			function=$(first_difference "$before/$file" "$after/$file") || exit 2
			[[ -n $function ]] || continue
			echo "$file: $function"
		fi
		differs=1
	done <<<"$files"
	exit "$differs"
}

# The paths of the manifest: `inputs` are compiled, `refused` must be refused.
read_manifest() {
	local kind path reason listed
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
	listed=$(git -C "$repository" ls-files --cached --others --exclude-standard 'benchmarks/*main.fa') ||
		fail "Git cannot list the benchmarks of $repository"
	while IFS= read -r path; do
		[[ -n $path ]] || continue
		grep -qxF -- "$path" <<<"$(printf '%s\n' "${inputs[@]}" "${refused[@]}")" ||
			fail "$path is not in $manifest: add it as an input, or as \`refused <path> <reason>\`"
	done <<<"$listed"
}

# Builds the compiler and sets `compiler` to the executable Cargo names,
# which must be newer than every source file of its dep-info.
build_compiler() {
	local sources source
	export LLVM_SYS_181_PREFIX="${LLVM_SYS_181_PREFIX:-$HOME/.local/llvm18/usr/lib/llvm-18}"
	export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
	[[ -d $LLVM_SYS_181_PREFIX ]] || fail "no LLVM 18 at $LLVM_SYS_181_PREFIX: run scripts/setup-llvm.sh"
	compiler=$(cd "$repository" && cargo build --quiet --release -p fa-codegen-llvm --example build --message-format=json-render-diagnostics |
		grep '"kind":\["example"\]' | grep '"name":"build"' | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p') ||
		fail "the compiler does not build"
	[[ -x $compiler ]] || fail "Cargo names no executable for the build example (got \`$compiler\`)"
	sources=$(<"$compiler.d") || fail "no dep-info next to $compiler"
	while IFS= read -r source; do
		[[ ! $source -nt $compiler ]] || fail "$compiler is older than $source: Cargo did not rebuild it"
	done < <(printf '%s\n' "${sources#*: }" | sed 's/\\ /\x01/g' | tr ' ' '\n' | tr '\001' ' ')
	echo "ir-oracle: $compiler (commit $(git -C "$repository" describe --always --dirty), ${options[*]}, every FA_* variable cleared)"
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
