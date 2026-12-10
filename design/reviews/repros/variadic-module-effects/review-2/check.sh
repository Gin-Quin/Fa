#!/bin/bash
# usage: check.sh file...: the diagnostics of the branch and of the base (98cadb5f), one line each
B=/home/castor/benches/fa/variadic-module-effects/target
for f in "$@"; do
	echo "=== $f"
	echo "--- branch"; $B/debug/fa check "$f" 2>&1 | grep -E "error\[|warning\[" | cut -c1-230
	echo "--- base"; $B/base-bin/fa check "$f" 2>&1 | grep -E "error\[|warning\[" | cut -c1-230
done
