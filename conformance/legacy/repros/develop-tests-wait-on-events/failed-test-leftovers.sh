#!/usr/bin/env bash
# Simulates a failing restart test: `fa develop` starts the busy program
# (spin of $1 ms) with its output piped to a reader, the "test" fails before
# its edit and its process exits (the reader dies), then lists what is left
# after $2 seconds. Usage: failed-test-leftovers.sh <milliseconds> <seconds>
set -u
repository=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
scratch=$repository/target/tmp/review-1/leftovers-$1
rm -rf "$scratch"; mkdir -p "$scratch/farm/library" "$scratch/farm/application"
printf 'export = { name = "farm" }\n' > "$scratch/farm/package.fa"
printf 'export function = (): Integer => %s\n' "$1" > "$scratch/farm/library/busy.fa"
printf 'use { now } = std.time\n\nexport function = () => {\n\tlet start = now()\n\tmutable spins = 0\n\twhile now() - start < library.busy() {\n\t\tspins += 1\n\t}\n\tconsole.log("done after {library.busy()}")\n}\n' > "$scratch/farm/application/main.fa"
cd "$scratch/farm"
mkfifo "$scratch/pipe"
head -c 1000000 < "$scratch/pipe" > "$scratch/log" &
reader=$!
FA_CACHE=$scratch/cache XDG_CACHE_HOME=$scratch/xdg FA_DEVELOP_RUNS=1 FA_WATCH_INTERVAL_MS=50 \
	"$repository/target/debug/fa" develop > "$scratch/pipe" 2>&1 &
echo "fa develop: $!"
sleep 4
echo "log so far:"; cat "$scratch/log"
kill "$reader"   # the test process exits
sleep "$2"
echo "left after $2 s:"
ps -eo pid,ppid,etimes,pcpu,args | grep -e "$scratch" -e "[f]a develop" | grep -v -e grep -e failed-test-leftovers
