#!/bin/bash
# Runs the compiler written in Fa, as `scripts/bootstrap.sh` built it last, on its own sources:
#
#   scripts/self.sh check checker
#   scripts/self.sh test packages/parser/library
#   scripts/self.sh conformance conformance/level-2
#   scripts/self.sh edits 6 conformance/edits conformance/modules
#
# `conformance` and `edits` build their runner first, so they test the compiler of `compiler/` as it
# is now. `edits` changes projects and compares the answers of `fa` with and without its cache.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
seed=$root/build/bootstrap/seed
if [ ! -x "$seed/bin/fa" ]; then
	echo "self: no compiler in $seed: run \`just bootstrap\` first" >&2
	exit 2
fi
if [ "${1-}" != conformance ] && [ "${1-}" != edits ]; then
	cd "$root/compiler"
	exec "$seed/bin/fa" "$@"
fi
runner=$1
shift
home=$root/build/$runner/home
rm -rf "$home"
mkdir -p "$home/bin"
for part in library libexec lib; do ln -s "$seed/$part" "$home/$part"; done
# Builds a package of `compiler/` in the home of the runner.
build() {
	(cd "$root/compiler" && "$seed/bin/fa" build "$1" --target=native --output="$root/build/$runner")
	mv "$root/build/$runner/native/$1" "$home/bin/$1"
}
build "$runner"
cd "$root"
if [ "$runner" = edits ]; then
	build fa
	# One of the projects has a test marked `only`, which is refused in a continuous integration.
	exec env -u CI "$home/bin/edits" "$home/bin/fa" "$@"
fi
exec "$home/bin/conformance" all "$@"
