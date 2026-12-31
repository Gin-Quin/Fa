#!/bin/bash
# Runs the compiler written in Fa, as `scripts/bootstrap.sh` built it last, on its own sources:
#
#   scripts/self.sh check checker
#   scripts/self.sh test packages/parser/library
#   scripts/self.sh conformance conformance/level-2
#
# `conformance` builds the runner first, so it tests the compiler of `compiler/` as it is now.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
seed=$root/build/bootstrap/seed
if [ ! -x "$seed/bin/fa" ]; then
	echo "self: no compiler in $seed: run \`just bootstrap\` first" >&2
	exit 2
fi
if [ "${1-}" != conformance ]; then
	cd "$root/compiler"
	exec "$seed/bin/fa" "$@"
fi
shift
(cd "$root/compiler" && "$seed/bin/fa" build conformance --target=native --output="$root/build/conformance")
home=$root/build/conformance/home
rm -rf "$home"
mkdir -p "$home/bin"
for part in library libexec lib; do ln -s "$seed/$part" "$home/$part"; done
mv "$root/build/conformance/native/conformance" "$home/bin/conformance"
cd "$root"
exec "$home/bin/conformance" all "$@"
