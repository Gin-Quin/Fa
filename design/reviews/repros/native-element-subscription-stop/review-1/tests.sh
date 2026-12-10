#!/bin/bash
# usage: tests.sh <package folder>: `fa test` on Bun and native, head and base
export PATH="$HOME/.cargo/bin:$HOME/.bun/bin:$HOME/.local/bin:$PATH" LLVM_SYS_181_PREFIX="$HOME/.local/llvm18/usr/lib/llvm-18" LD_LIBRARY_PATH="$HOME/.local/llvm18/usr/lib/x86_64-linux-gnu"
head=/home/castor/benches/fa/native-leftovers/target/debug/fa
base=/home/castor/benches/fa/tooling-leftovers/target/debug/fa   # HEAD 3e6340a2, clean
run() { echo "--- $LABEL"; (ulimit -v 2000000; taskset -c 0-6 timeout 120 "$@" 2>&1 | head -${LINES_SHOWN:-25}; exit ${PIPESTATUS[0]}); echo "exit $?"; }
command=${2:-test}
export FA_CACHE=/home/castor/benches/fa/native-leftovers/target/tmp/review-1/cache
LABEL="head check" run $head check $1 || exit
LABEL="head $command bun" run $head $command $1
LABEL="head $command native (JIT)" run $head $command --target=native $1
LABEL="head $command native FA_JIT=0" FA_JIT=0 run $head $command --target=native $1
export FA_CACHE=/home/castor/benches/fa/native-leftovers/target/tmp/review-1/cache-base
LABEL="base $command native (JIT)" run $base $command --target=native $1
LABEL="base $command native FA_JIT=0" FA_JIT=0 run $base $command --target=native $1
