#!/usr/bin/env bash
# Runs every single-file fixture that prints (a `-- prints:` comment, no `-- file:` section) of the analyzer's
# cases, the CLI programs and the LLVM programs natively under Valgrind: each is built by the `build` example of
# fa-codegen-llvm (built once in release) with `--target=native <level> --leak-check` (the runtime then allocates
# with malloc; a plain build recycles its blocks in free lists, where Valgrind sees nothing), then run from its
# package root, with its `-- args:`, under `valgrind -q --error-exitcode=9` for at most 120 s (its `-- overflow-checks:`
# and `-- asynchronous:` given to the build, as the LLVM runner does).
# Only clean runs, listed skips and annotated compiler refusals pass. The manifest and verdicts.tsv
# (verdict, exit status, path, optional skip reason) are kept in target/tmp/valgrind-fixtures/<O0|O3>/
# with logs for non-clean jobs. A failed worker, missing result or empty selection fails the sweep.
# Usage: scripts/valgrind-fixtures.sh [-O0|-O3 (-O0)] [filter (a path's substring, as FA_PROGRAMS)];
# FA_VALGRIND_JOBS jobs (default 3) on cores 0 to 6.
set -uo pipefail
expected=(
	'packages/cli/tests/programs/js-worker-cancel/main.fa: needs Store.worker.fa alongside it, outside this single-file sweep'
	'packages/cli/tests/programs/stack-overflow.fa: its subject is the stack overflow, which Valgrind reports'
	'packages/codegen-llvm/tests/programs/stack_overflow.fa: its subject is the stack overflow, which Valgrind reports'
	'packages/cli/tests/programs/benchmark-fib.fa: over 120 s under Valgrind'
	'packages/cli/tests/programs/benchmark-mandelbrot.fa: over 120 s under Valgrind'
	'packages/cli/tests/programs/js-list-prepend.fa: over 120 s under Valgrind (6 s at -O0 without it)'
	'packages/codegen-llvm/tests/programs/segmentation-fault.foreign.fa: its subject is the fault, which Valgrind reports'
)
level=${1:--O0}
filter=${2:-}
[[ $level == -O[0-3] ]] || { echo "usage: scripts/valgrind-fixtures.sh [-O0|-O3] [filter]"; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
export level expected_list
expected_list=$(printf '%s\n' "${expected[@]}"
	sed -n 's|^[a-z]|packages/&|p' "$root/packages/codegen-llvm/tests/expected-skips/native.txt") || exit 2
export OUT=$root/target/tmp/valgrind-fixtures/${level#-}
export LLVM_SYS_181_PREFIX="${LLVM_SYS_181_PREFIX:-$HOME/.local/llvm18/usr/lib/llvm-18}"
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
command -v valgrind > /dev/null || { echo 'valgrind is not on the PATH'; exit 2; }
BUILD=$(cd "$root" && taskset -c 0-6 cargo build --quiet --release -p fa-codegen-llvm --example build \
	--message-format=json-render-diagnostics | grep '"name":"build"' | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p') || exit 2
[[ -x $BUILD ]] || { echo "the build example does not build (got \`$BUILD\`)"; exit 2; }
export BUILD
rm -rf "${OUT:?}" && mkdir -p "$OUT" || exit 2
one() {
	local path=$2 folder="$OUT/$1" program status verdict arguments options reason expected_exit
	if reason=$(grep -F "$path:" <<< "$expected_list"); then
		printf 'expected\t-\t%s\t%s\n' "$path" "${reason#*: }"
		return
	fi
	program="$folder/$(basename "$path" .fa)"
	mkdir -p "$folder" || return 1
	read -ra arguments <<< "$(sed -n 's/^-- \(args\|arguments\): *//p' "$path" | head -1)"
	read -ra options <<< "$(sed -n 's/.*-- \(overflow-checks\|asynchronous\): \(true\|false\).*/--\1=\2/p' "$path" | xargs)"
	(cd "$(dirname "$path")" && timeout 120 "$BUILD" "$root/$path" --target=native "$level" --leak-check \
		"${options[@]}" --output="$folder" > "$folder/build.txt" 2>&1 < /dev/null)
	status=$?
	if (( status != 0 )); then
		verdict=build-failed
		if (( status == 124 )); then
			verdict=build-timeout
		elif (( status == 1 )) && grep -Eq -- '--[[:space:]]*(error\b|pending\b|skip-target:([[:space:]]+[^ ]+)*[[:space:]]+native([[:space:]]|$))' "$path" &&
			grep -Eq 'error\[|not supported by the native backend yet' "$folder/build.txt"; then
			verdict=not-built
		fi
		printf '%s\t%s\t%s\n' "$verdict" "$status" "$path"
		return
	fi
	expected_exit=$(sed -n 's/.*-- exit: *\([0-9]*\).*/\1/p' "$path")
	# As in the LLVM program suite, JavaScript-only annotations do not describe
	# native overflow. Still check the native run for memory errors.
	if [[ $path == *javascript* ]]; then expected_exit=0; fi
	(cd "${path%%/tests/*}" && timeout 120 valgrind -q --error-exitcode=9 "$program" "${arguments[@]}" \
		> "$folder/run.txt" 2>&1 < /dev/null)
	status=$?
	case $status in
		9 | 102) verdict=errors ;;
		124) verdict=timeout ;;
		126 | 127) verdict=not-run ;;
		"${expected_exit:-0}") verdict=clean ;;
		*) verdict=unexpected-exit ;;
	esac
	[[ -x $program ]] || verdict=not-run
	[[ $verdict == clean ]] && grep -q '^==[0-9]*==' "$folder/run.txt" && verdict=errors
	printf '%s\t%s\t%s\n' "$verdict" "$status" "$path"
	if [[ $verdict == clean ]]; then rm -rf "$folder"; fi
}
export -f one
export root
start=$(date +%s)
cd "$root" || exit 2
# GNU grep -L can return 1 even when it printed every input path.
grep -rl --include='*.fa' -e '-- prints:' packages/analyzer/tests/cases packages/cli/tests/programs \
	packages/codegen-llvm/tests/programs |
	xargs -r -d '\n' bash -c 'grep -L -e "^\s*-- file:" "$@" || [[ $? == 1 ]]' _ |
	grep -F -- "$filter" | sort > "$OUT/manifest" || { echo "fixture discovery failed or no fixtures matched: $filter" >&2; exit 1; }
nl -w1 -s $'\t' "$OUT/manifest" | tr '\t\n' '\0\0' |
	nice taskset -c 0-6 xargs -0 -r -P "${FA_VALGRIND_JOBS:-3}" -n 2 bash -c 'one "$0" "$1"' > "$OUT/verdicts.tsv" ||
	{ echo "fixture worker failed" >&2; exit 1; }
cut -f3 "$OUT/verdicts.tsv" | sort | diff -u "$OUT/manifest" - || { echo "incomplete fixture results" >&2; exit 1; }
echo "valgrind-fixtures $level: $(cut -f1 "$OUT/verdicts.tsv" | sort | uniq -c | xargs) in $(($(date +%s) - start)) s," \
	"${FA_VALGRIND_JOBS:-3} jobs, load $(cut -d' ' -f1 /proc/loadavg)"
awk -F '\t' '$1 != "clean" && $1 != "not-built" && $1 != "expected" { print; failed=1 } END { exit failed }' "$OUT/verdicts.tsv"
