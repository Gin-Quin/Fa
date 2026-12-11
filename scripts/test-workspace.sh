#!/usr/bin/env bash
# Runs every test of the workspace, as `cargo test --workspace` does, with the test binaries running
# concurrently: at most FA_TEST_JOBS binaries at once (default 3), the longest of the previous complete
# run first (binaries without a recorded time start before the others), the doc tests as one more job.
# Each binary runs alone, from its package's folder, as cargo runs it; its output is printed in one
# block when it ends. Usage, as cargo test's: `scripts/test-workspace.sh [cargo options] [-- test arguments]`
# (e.g. `--exclude fa-codegen-llvm`, `-- --ignored`): the options select the binaries, the test arguments are
# given to every binary; `-p <package>` (repeatable) runs those packages' binaries and doc tests instead of
# the workspace's; with a target selector (`--lib`, `--test <name>`…) the doc tests run only if cargo
# would run them. `--light` leaves out the heavy binaries (below), names them, and keeps the recorded
# times. Exits with 1 if the build, any test, or any job failed or did not finish.
set -uo pipefail

jobs=${FA_TEST_JOBS:-3}
[[ $jobs =~ ^[1-9][0-9]*$ ]] || { echo "error: FA_TEST_JOBS must be a positive integer, not \`$jobs\`" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 1
scratch=$(mktemp -d "${TMPDIR:-/tmp}/fa-test-workspace.XXXXXX")
trap 'rm -rf "$scratch"' EXIT

options=()
selection=()
workspace=
doc=1
light=
# The heavy binaries, which `--light` leaves out: those the engineer's gate runs under the machine's lock.
heavy='-p fa-codegen-llvm --test main,-p fa-codegen-llvm --test programs,-p fa-codegen-llvm --test both_levels,-p fa --test programs,-p fa --test packages'
while [ $# -gt 0 ] && [ "$1" != -- ]; do
	case $1 in
	--doc) echo 'error: run the doc tests alone with `cargo test --doc` (and `--workspace` or `-p <package>`)' >&2 && exit 1 ;;
	--lib | --bin* | --test* | --example* | --bench* | --all-targets) doc= ;;
	--workspace | --all) workspace=1 && shift && continue ;;
	--light) light=1 && shift && continue ;;
	-p | --package) [ $# -ge 2 ] || { echo "error: $1 needs a package name" >&2 && exit 1; }
		selection+=(-p "$2") && shift 2 && continue ;;
	--package=*) selection+=(-p "${1#*=}") && shift && continue ;;
	-p*) selection+=(-p "${1#-p}") && shift && continue ;;
	--target-dir) export CARGO_TARGET_DIR=$2 && shift 2 && continue ;;
	--target-dir=*) export CARGO_TARGET_DIR=${1#*=} && shift && continue ;;
	esac
	options+=("$1")
	shift
done
[ $# -gt 0 ] && shift
# `--workspace` wins over `-p`, as for cargo.
[ ${#selection[@]} -gt 0 ] && [ -z "$workspace" ] || selection=(--workspace)

cargo test "${selection[@]}" "${options[@]}" --no-run --message-format=json-render-diagnostics >"$scratch/build.json" || exit 1
target=$(cargo metadata --format-version=1 --no-deps | jq -r .target_directory)
times="$target/test-workspace-times.tsv"
touch "$times" "$scratch/results" "$scratch/finished"
# The library path of the binaries: the folders of the shared libraries this build made and the
# `linked_paths` of its build scripts, then the toolchain's libraries, then the inherited path.
libraries=$(jq -r 'if .reason == "compiler-artifact" then .filenames[] | select(endswith(".so")) | sub("/[^/]*$"; "")
	elif .reason == "build-script-executed" then .linked_paths[] | sub("^[a-z]+="; "") else empty end' \
	"$scratch/build.json" | awk '!seen[$0]++' | paste -sd:)
libraries="${libraries:+$libraries:}$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

# One line per binary: the options of cargo test that run it alone (its key, for its duration), its name
# as cargo prints it, its package's folder, its executable. Its line in the schedule is its identity.
jq -r 'select(.reason == "compiler-artifact" and .executable != null and .profile.test)
	| (.package_id | capture("#(?<name>[^@]+)@").name) as $package
	| (.manifest_path | rtrimstr("/Cargo.toml")) as $folder
	| (.target.src_path | ltrimstr($folder + "/")) as $source
	| .executable as $executable
	| if .target.kind == ["test"] then ["--test " + .target.name, $source]
	  elif .target.kind == ["bench"] then ["--bench " + .target.name, $source]
	  elif .target.kind == ["bin"] or .target.kind == ["example"]
	  then ["--" + .target.kind[0] + " " + .target.name, "unittests " + $source]
	  else ["--lib", "unittests " + $source] end
	| ["-p " + $package + " " + .[0], .[1], $folder, $executable] | @tsv' "$scratch/build.json" \
	>"$scratch/binaries.tsv" && [ -s "$scratch/binaries.tsv" ] || exit 1
[ -z "$doc" ] || printf -- '%s --doc\tdoc tests\t%s\tdoc\n' "${selection[*]}" "$root" >>"$scratch/binaries.tsv"

# Longest recorded first, unknown ones before every known one, so a new binary never starts last.
awk -F '\t' -v heavy="${light:+,$heavy,}" -v left="$scratch/heavy" 'FILENAME == ARGV[1] { seconds[$1] = $2; next }
	index(heavy, "," $1 ",") { printf "%s%s", (count++ ? ", " : "left out (heavy): "), $1 >left; next }
	{ print (($1 in seconds) ? seconds[$1] : 1e9) "\t" $0 }' \
	"$times" "$scratch/binaries.tsv" | sort -t $'\t' -k1,1gr | cut -f2- >"$scratch/order.tsv"

run_binary() {
	local identity=$1 key=$2 display=$3 folder=$4 executable=$5 output="$scratch/$1.log" status start=$SECONDS
	shift 5
	if [ "$executable" = doc ]; then
		cargo test "${selection[@]}" "${options[@]}" --doc -- "$@" >"$output" 2>&1 </dev/null
	else
		(cd "$folder" && CARGO_MANIFEST_DIR="$folder" LD_LIBRARY_PATH="$libraries" "$executable" "$@") \
			>"$output" 2>&1 </dev/null
	fi
	status=$?
	(
		flock 9
		[ "$executable" = doc ] || printf '     Running %s (%s)\n' "$display" "${executable#"$root"/}"
		cat "$output"
		printf '%s\t%s\n' "$key" "$((SECONDS - start))" >>"$scratch/times.tsv"
		if [ "$status" != 0 ]; then
			kept="$target/test-failures/$(date +%m%d-%H%M%S)-${executable##*/}.log"
			mkdir -p "$target/test-failures" && cp "$output" "$kept"
			printf 'error: test failed, to rerun pass `%s` (output kept in %s)\n\n' "$key" "$kept"
			printf '%s (output kept in %s)\n' "$key" "$kept" >>"$scratch/failed"
		fi
		grep -h '^test result:' "$output" >>"$scratch/results"
		printf '%s\n' "$identity" >>"$scratch/finished"
	) 9>"$scratch/lock"
	return "$status"
}

# A worker's status is its binary's; a killed worker's is not zero either.
running=0 identity=0 worker=0
while IFS=$'\t' read -r key display folder executable; do
	if [ "$running" -ge "$jobs" ]; then
		wait -n || worker=$?
		running=$((running - 1))
	fi
	running=$((running + 1)) identity=$((identity + 1))
	run_binary "$identity" "$key" "$display" "$folder" "$executable" "$@" &
done <"$scratch/order.tsv"
for ((; running > 0; running--)); do wait -n || worker=$?; done
# A job killed before its record is a failure too.
awk -F '\t' 'FILENAME == ARGV[1] { finished[$1]; next } !(FNR in finished) { print $1 " (did not finish)" }' \
	"$scratch/finished" "$scratch/order.tsv" >>"$scratch/failed"
[ "$worker" = 0 ] || [ -s "$scratch/failed" ] || echo "a worker ended with status $worker" >>"$scratch/failed"

# Durations of a run without test arguments only: those filter the tests and would reorder the next runs.
# A complete run replaces them; a partial one merges its own under a lock, renamed in place: runs sharing
# the target folder keep each other's.
if [ $# = 0 ] && [ -z "$light" ]; then
	partial=1
	[ ${#options[@]} != 0 ] || [ "${selection[*]}" != --workspace ] || partial=
	(
		flock 8
		awk -F '\t' '!seen[$1]++' "$scratch/times.tsv" ${partial:+"$times"} >"$times.new" && mv "$times.new" "$times"
	) 8>"$times.lock"
fi
awk '{ passed += $4; failed += $6; ignored += $8 }
	END { printf "\nworkspace: %d test results, %d passed; %d failed; %d ignored\n", NR, passed, failed, ignored }' \
	"$scratch/results"
# The newest twenty outputs of failed binaries are kept.
ls -t "$target/test-failures"/*.log 2>/dev/null | tail -n +21 | xargs -r rm --
[ ! -e "$scratch/heavy" ] || echo "$(<"$scratch/heavy")"
if [ -s "$scratch/failed" ]; then
	printf 'error: %d test binaries failed:\n' "$(wc -l <"$scratch/failed")"
	sed 's/^/    /' "$scratch/failed"
	exit 1
fi
exit 0
