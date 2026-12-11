#!/usr/bin/env bash
# Runs every single-file fixture that prints (a `-- prints:` comment, no `-- file:` section) of the analyzer's
# cases, the CLI programs and the LLVM programs natively under Valgrind: each is built by the `build` example of
# fa-codegen-llvm (built once in release) with `--target=native <level> --leak-check` (the runtime then allocates
# with malloc; a plain build recycles its blocks in free lists, where Valgrind sees nothing), then run from its
# folder, with its `-- args:`, under `valgrind -q --error-exitcode=9` for at most 120 s (its `-- overflow-checks:`
# and `-- asynchronous:` given to the build, as the LLVM runner does).
# Verdicts: clean, errors (Valgrind's, or the leak check's exit 102), not-built (refused, or not lowered natively: counted, not a failure), not-run (the
# executable did not start), timeout, expected (listed below or in the LLVM runner's
# expected-skips/native.txt, with its reason; not run). Exits 1 on errors, a
# timeout or a run that did not start. One row per program in target/tmp/valgrind-fixtures/<O0|O3>/verdicts.tsv
# (verdict, exit status, path), beside the outputs of the programs that are not clean (a folder per row number).
# Usage: scripts/valgrind-fixtures.sh [-O0|-O3 (-O0)] [filter (a path's substring, as FA_PROGRAMS)];
# FA_VALGRIND_JOBS jobs (default 3) on cores 0 to 6.
set -u
expected=(
	'packages/cli/tests/programs/stack-overflow.fa: its subject is the stack overflow, which Valgrind reports'
	'packages/codegen-llvm/tests/programs/stack_overflow.fa: its subject is the stack overflow, which Valgrind reports'
	'packages/cli/tests/programs/benchmark-fib.fa: over 120 s under Valgrind'
	'packages/cli/tests/programs/benchmark-mandelbrot.fa: over 120 s under Valgrind'
	'packages/cli/tests/programs/js-list-prepend.fa: over 120 s under Valgrind (6 s at -O0 without it)'
	'packages/codegen-llvm/tests/programs/segmentation-fault.foreign.fa: its subject is the fault, which Valgrind reports'
	'packages/analyzer/tests/cases/references/review-links-engines.fa: reads a freed default argument natively (design/todo.md, valgrind-fixtures-script)'
)
level=${1:--O0}
filter=${2:-}
[[ $level == -O[0-3] ]] || { echo "usage: scripts/valgrind-fixtures.sh [-O0|-O3] [filter]"; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
export level expected_list
expected_list=$(printf '%s\n' "${expected[@]}"
	sed -n 's|^[a-z]|packages/&|p' "$root/packages/codegen-llvm/tests/expected-skips/native.txt")
export OUT=$root/target/tmp/valgrind-fixtures/${level#-}
export LLVM_SYS_181_PREFIX="${LLVM_SYS_181_PREFIX:-$HOME/.local/llvm18/usr/lib/llvm-18}"
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
command -v valgrind > /dev/null || { echo 'valgrind is not on the PATH'; exit 2; }
BUILD=$(cd "$root" && taskset -c 0-6 cargo build --quiet --release -p fa-codegen-llvm --example build \
	--message-format=json-render-diagnostics | grep '"name":"build"' | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p')
[[ -x $BUILD ]] || { echo "the build example does not build (got \`$BUILD\`)"; exit 2; }
export BUILD
rm -rf "${OUT:?}" && mkdir -p "$OUT"
one() {
	local number=$1 path=$2 folder="$OUT/$1" program status verdict arguments options reason
	if reason=$(grep -F "$path:" <<< "$expected_list"); then printf 'expected\t-\t%s (%s)\n' "$path" "${reason#*: }"; return; fi
	program="$folder/$(basename "$path" .fa)"
	mkdir -p "$folder"
	read -ra arguments <<< "$(sed -n 's/^-- \(args\|arguments\): *//p' "$path" | head -1)"
	read -ra options <<< "$(sed -n 's/.*-- \(overflow-checks\|asynchronous\): \(true\|false\).*/--\1=\2/p' "$path" | xargs)"
	if ! (cd "$(dirname "$path")" && timeout 120 "$BUILD" "$root/$path" --target=native "$level" --leak-check \
		"${options[@]}" --output="$folder" > "$folder/build.txt" 2>&1 < /dev/null); then
		printf 'not-built\t-\t%s\n' "$path"; return
	fi
	(cd "$(dirname "$path")" && timeout 120 valgrind -q --error-exitcode=9 "$program" "${arguments[@]}" \
		> "$folder/run.txt" 2>&1 < /dev/null)
	status=$?
	case $status in 9 | 102) verdict=errors ;; 124) verdict=timeout ;; 126 | 127) verdict=not-run ;; *) verdict=clean ;; esac
	[[ -x $program ]] || verdict=not-run
	[[ $verdict == clean ]] && grep -q '^==[0-9]*==' "$folder/run.txt" && verdict=errors
	printf '%s\t%s\t%s\n' "$verdict" "$status" "$path"
	[[ $verdict == clean ]] && rm -rf "$folder"
}
export -f one
export root
start=$(date +%s)
cd "$root" || exit 2
grep -rl --include='*.fa' -e '-- prints:' packages/analyzer/tests/cases packages/cli/tests/programs \
	packages/codegen-llvm/tests/programs | xargs grep -L -e '^\s*-- file:' | grep -F -- "$filter" | sort | nl -w1 -s' ' |
	nice taskset -c 0-6 xargs -r -P "${FA_VALGRIND_JOBS:-3}" -L 1 bash -c 'one "$0" "$1"' > "$OUT/verdicts.tsv"
grep -v '^\(clean\|not-built\|expected\)' "$OUT/verdicts.tsv"
echo "valgrind-fixtures $level: $(cut -f1 "$OUT/verdicts.tsv" | sort | uniq -c | xargs) in $(($(date +%s) - start)) s," \
	"${FA_VALGRIND_JOBS:-3} jobs, load $(cut -d' ' -f1 /proc/loadavg)"
! grep -q '^\(errors\|timeout\|not-run\)' "$OUT/verdicts.tsv"
