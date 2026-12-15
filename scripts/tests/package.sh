#!/usr/bin/env bash
# From the repository root, with the build inputs in scripts/packaging.md.
set -euo pipefail

export LC_ALL=C
mkdir -p target
scratch=$(mktemp -d "$PWD/target/package test.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
package=$PWD/scripts/package.sh
source "$package"
chmod g+s "$scratch"
parent="$scratch/"$'tools: libLLVM => not found\nsecond line\n\t\tlibother.so (TEST) => not found\n[*]?\\\n'
mkdir "$parent"
ln -s "$parent" "$scratch/-alias"
archive=$("$package" build "$scratch/-alias")
[[ $(stat -c %a "$archive") == 644 ]]
tar -tvf "$archive" | awk '
	/^d/ { expected = "drwxr-xr-x" }
	/^-/ { expected = $6 ~ /\/(bin|libexec)\// ? "-rwxr-xr-x" : "-rw-r--r--" }
	$1 != expected { print "Unexpected archive mode:", $0; exit 1 }
'
root="$parent/first install"
umask 077
cd "$scratch"
"$package" install "$archive" "$root"
[[ -g $scratch && -g $parent ]]
reject() {
	if "$@" > "$scratch/diagnostic" 2>&1; then
		echo "Unexpected success: $*" >&2
		exit 1
	fi
	cat "$scratch/diagnostic"
}
reject "$package" install "$archive" "$root"
printf 'error: Destination already exists: %s\n' "$root" | cmp - "$scratch/diagnostic"

unset LD_LIBRARY_PATH FA_JS_RUNTIME
export FA_CACHE="$scratch/cache"
mkdir competing
for tool in fa-native bun node ld.lld wasm-ld llvm-ar llvm-objcopy; do
	printf '#!/bin/sh\ntouch "%s/other-used"\nexit 91\n' "$scratch" > "competing/$tool"
	chmod +x "competing/$tool"
done
export PATH="$scratch/competing:$PATH"
echo 'console.log("42")' > main.fa
for place in "$root" "$scratch/"$'moved: libLLVM- not foundry\n\tlibLLVM-test.so => not found\n'; do
	if [[ $place != "$root" ]]; then mv "$root" "$place"; fi
	ln -sf "$place/bin/fa" competing/fa
	version=$(fa version)
	[[ $archive == "$scratch/-alias/fa-${version#fa }-linux-x86_64.tar.gz" ]]
	fa check main.fa
	fa run main.fa > actual
	grep -qx 42 actual
	for target in native wasm; do
		FA_JIT=0 fa run --target="$target" main.fa > actual
		grep -qx 42 actual
	done
	[[ ! -e other-used ]]
done

cd "$place"
[[ -z $(find . ! -type f ! -type d) ]]
[[ -z $(find . -type d ! -perm 755) ]]
{
	echo bin/fa
	printf 'libexec/%s\n' bun fa-native ld.lld llvm-ar llvm-objcopy wasm-ld
} | diff -u - <(find . -type f -perm 755 -printf '%P\n' | sort)
{
	echo lib/libLLVM-18.so.18.1
	printf 'licenses/%s\n' Bun.md Fa LLVM.txt Unicode.txt libllvm18 lld-18 lld.txt llvm-18
} | diff -u - <(find . -type f ! -perm 755 -printf '%P\n' | sort)
[[ -z $(find lib licenses -type f ! -perm 644) ]]
[[ $(libexec/bun --revision) == 1.4.5+a7733435c ]]
check_dependencies "$PWD" bin/* libexec/* lib/*

# Supply incomplete archives and a different Bun, even with working tools on PATH.
reject_tree() {
	tar -cf "$scratch/bad.tar" .
	reject "$package" install "$scratch/bad.tar" "$parent/retry"
	grep -qF "$1" "$scratch/diagnostic"
	[[ ! -e "$parent/retry" && -z $(find "$parent" -name '.fa.*' -print -quit) ]]
}
for file in libexec/wasm-ld lib/libLLVM-18.so.18.1 libexec/bun; do
	mv "$file" "$scratch/saved"
	expected="$file"
	if [[ $file == libexec/bun ]]; then
		printf '#!/bin/sh\necho 1.4.4\n' > "$file"
		chmod +x "$file"
		expected="Expected bun 1.4.5"
	fi
	reject_tree "$expected"
	mv "$scratch/saved" "$file"
done

printf '#!/bin/sh\nexit 0\n' > libexec/fa-native
reject_tree "Cannot inspect libexec/fa-native"

# One program requires a versioned symbol. Check the working, older and missing library.
echo 'int value(void) { return 0; }' > "$scratch/value.c"
for version in 2 1; do
	echo "TEST_$version { global: value; };" > "$scratch/map"
	cc -shared -fPIC "$scratch/value.c" -Wl,--version-script="$scratch/map" -o lib/libfa-test.so
	if [[ $version == 2 ]]; then
		echo 'extern int value(void); int main(void) { return value(); }' |
			cc -x c - -Llib -lfa-test -Wl,-rpath,'$ORIGIN/../lib' -o libexec/fa-native
		libexec/fa-native
	fi
done
reject_tree "libfa-test.so (TEST_2) => not found"
rm lib/libfa-test.so
reject_tree "libfa-test.so => not found"
cd "$scratch"
"$package" install "$archive" "-alias/retry"
"$parent/retry/bin/fa" version
