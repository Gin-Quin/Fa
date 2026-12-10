#!/usr/bin/env bash
# Runs each single-file fixture that calls `sleep` on Bun (natively with FA_STALL_TARGET=native,
# its executable: the JIT of `fa run` would compile under the quota), once freely, then `runs`
# times under a CPU quota, which stalls the process up to about 100 ms once it has used its share,
# and lists those whose output differs from the free run or from their `-- prints:` lines:
# their printed order depends on a timer's margin (design/decisions.md, "A fixture's printed
# order follows from events, never from a timer's margin"). Needs the user's cgroup CPU
# controller (`systemd-run --user`) and `target/debug/fa` (or `$FA`).
# Usage: scripts/stall-fixtures.sh [quota (1%)] [runs (3)] [filter (a path's substring)]
set -u
quota=${1:-1%}
runs=${2:-3}
filter=${3:-}
root=$(cd "$(dirname "$0")/.." && pwd)
fa=${FA:-$root/target/debug/fa}
target=${FA_STALL_TARGET:-bun}
bun=$(command -v bun || echo "$HOME/.bun/bin/bun")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$root"
systemd-run --user --scope -q true || { echo 'needs systemd-run --user with the CPU controller'; exit 2; }
found=0
while read -r file; do
	if grep -q -- '^-- file:' "$file"; then echo "skipped (several files): $file"; continue; fi
	dir=$work/$(echo "$file" | tr / _)
	mkdir -p "$dir"
	source=main.fa
	[[ $file == *.foreign.fa ]] && source=main.foreign.fa
	cp "$file" "$dir/$source"
	if ! "$fa" build "$dir/$source" --target="$target" --output="$dir/out" > "$dir/build.log" 2>&1; then
		echo "skipped (does not build for $target): $file"
		continue
	fi
	program=("$bun" "$dir/out/bun/main.js")
	[[ $target == native ]] && program=("$dir/out/native/${source%.fa}")
	read -ra arguments <<< "$(sed -n 's/^-- \(args\|arguments\): *//p' "$file" | head -1)"
	sed -n 's/.*-- prints: \{0,1\}//p' "$file" > "$dir/expected.txt"
	timeout 60 "${program[@]}" "${arguments[@]}" > "$dir/free.txt" 2> /dev/null
	differing=""
	if [[ -s $dir/expected.txt ]] && ! cmp -s "$dir/expected.txt" "$dir/free.txt"; then differing="free run"; fi
	for run in $(seq "$runs"); do
		systemd-run --user --scope -q -p CPUQuota="$quota" -- \
			timeout 120 "${program[@]}" "${arguments[@]}" > "$dir/stalled.txt" 2> /dev/null
		cmp -s "$dir/free.txt" "$dir/stalled.txt" || differing="${differing:+$differing, }run $run"
	done
	if [[ -n $differing ]]; then echo "DIFFERS ($differing): $file"; found=1; fi
done < <(grep -rl --include='*.fa' 'sleep(' packages/cli/tests/programs packages/analyzer/tests/cases \
	packages/codegen-llvm/tests/programs | grep -F -- "$filter" | sort)
exit $found
