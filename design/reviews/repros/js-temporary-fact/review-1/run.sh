#!/bin/bash
# usage: run.sh file.foreign.fa...   prints head-bun / base-bun / native outputs when they differ
export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$HOME/.local/bin:$PATH" LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18" LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
HEAD=/home/castor/benches/fa/js-detached-arguments/target/debug
BASE=/home/castor/benches/fa/tooling-leftovers/target/debug
for f in "$@"; do
	h=$(timeout 60 taskset -c 0-6 $HEAD/fa run "$f" 2>&1)
	n=$(timeout 120 taskset -c 0-6 $HEAD/examples/build "$f" --target=native -O0 --leak-check --run 2>&1)
	if [ "$h" == "$n" ]; then echo "== $(basename $f): SAME $(echo "$h" | grep -c "error\[") errors"; [ -n "$SHOW" ] && echo "$h"; continue; fi
	b=$(timeout 60 taskset -c 0-6 $BASE/fa run "$f" 2>&1)
	echo "== $(basename $f): DIFFER (base bun $([ "$b" == "$h" ] && echo same-as-head || ([ "$b" == "$n" ] && echo same-as-native || echo third)))"
	echo "-- head bun"; echo "$h"; echo "-- native"; echo "$n"
	[ "$b" != "$h" ] && { echo "-- base bun"; echo "$b"; }
done
