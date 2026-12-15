#!/usr/bin/env bash
# Build from the repository root or install a trusted archive. See packaging.md.
set -euo pipefail
export LC_ALL=C
umask 022

fail() {
	echo "error: $*" >&2
	exit 1
}

tools=(ld.lld wasm-ld llvm-ar llvm-objcopy)
library=libLLVM-18.so.18.1
bun_hash=f05d28a3862f4b84395c7fa32480b835dd47482e80b7e7a49a115227f0c06083

# Check the same tree before archiving and before moving it into place.
check_tree() (
	unset LD_LIBRARY_PATH
	cd -P -- "$1"
	[[ -z $(find . ! -type f ! -type d -print -quit) ]] || fail "Expected regular files and directories"
	for file in lib/"$library" licenses/{Fa,Unicode.txt,Bun.md,LLVM.txt,lld.txt,libllvm18,llvm-18,lld-18}; do
		[[ -f $file && -s $file ]] || fail "Missing $file"
	done
	echo "$bun_hash  libexec/bun" | sha256sum --check --status || fail "Expected bun 1.4.5 for Linux x86-64"
	for file in bin/fa libexec/{fa-native,bun} "${tools[@]/#/libexec/}"; do
		[[ -f $file && -x $file ]] || fail "Missing executable $file"
		# Verbose ldd reports both missing objects and missing versions as unresolved records.
		dependencies=$(ldd -v "$file") || fail "Cannot inspect $file"
		[[ $dependencies$'\n' != *$' => not found\n'* ]] || fail "Missing dependencies of $file: $dependencies"
		case $file in
			bin/fa|libexec/fa-native|libexec/bun)
				[[ $'\n'$dependencies != *$'\n\tlibLLVM'* ]] || fail "$file requires shared LLVM" ;;
			*)
				[[ $dependencies == *"$library => $PWD/libexec/../lib/$library "* ]] ||
					fail "$file must load the bundled $library" ;;
		esac
	done
	# A parent can pass on setgid or default permissions despite the umask.
	chmod -R u=rwX,go=rX,g-s .
)

stage() {
	scratch=$(mktemp -d -- "$1/.fa.XXXXXXXX")
	trap 'rm -rf -- "$scratch"' EXIT
}

[[ $(uname -sm) == 'Linux x86_64' ]] || fail "Requires Linux x86-64"
case ${1:-} in
	build)
		[[ $# == 2 ]] || fail "Usage: $0 build OUTPUT_DIRECTORY"
		prefix=${LLVM_SYS_181_PREFIX:?See scripts/packaging.md}
		export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/static-llvm}"
		host=$(rustc --print host-tuple)
		[[ $host == x86_64-unknown-linux-gnu ]] || fail "Expected x86_64-unknown-linux-gnu"
		bun=$(command -v bun) || fail "Put bun 1.4.5 on PATH"
		scripts/test-static-llvm.sh >&2
		release="$CARGO_TARGET_DIR/$host/release"
		version=$("$release/fa" version)
		name="fa-${version#fa }-linux-x86_64"
		mkdir -p -- "$2"
		stage "$2"
		root="$scratch/$name"
		mkdir "$root" "$root"/{bin,libexec,lib,licenses}
		install "$release/fa" "$root/bin/"
		install "$release/fa-native" "$bun" "$root/libexec/"
		for tool in "${tools[@]}"; do
			install "$prefix/bin/$tool" "$root/libexec/$tool"
		done
		install -m644 "$prefix/../x86_64-linux-gnu/$library" "$root/lib/"
		install -m644 LICENSE "$root/licenses/Fa"
		install -m644 packages/codegen-llvm/runtime/unicode/17.0.0/LICENSE.txt "$root/licenses/Unicode.txt"
		install -m644 scripts/licenses/{Bun.md,LLVM.txt,lld.txt} "$root/licenses/"
		for package in llvm-18 lld-18 libllvm18; do
			install -m644 "$prefix/../../share/doc/$package/copyright" "$root/licenses/$package"
		done
		check_tree "$root"
		tar --force-local --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -czf "$scratch/$name.tar.gz" -C "$scratch" "$name"
		chmod 644 "$scratch/$name.tar.gz"
		mv -T -- "$scratch/$name.tar.gz" "$2/$name.tar.gz"
		echo "$2/$name.tar.gz"
		;;
	install)
		[[ $# == 3 ]] || fail "Usage: $0 install ARCHIVE NEW_DIRECTORY"
		[[ ! -e $3 && ! -L $3 ]] || fail "Destination already exists: $3"
		stage "$(dirname -- "$3")"
		mkdir "$scratch/tree"
		tar --force-local --no-same-owner --strip-components=1 -xf "$2" -C "$scratch/tree"
		check_tree "$scratch/tree"
		mv -T -- "$scratch/tree" "$3"
		;;
	*) fail "Usage: $0 build OUTPUT_DIRECTORY | install ARCHIVE NEW_DIRECTORY" ;;
esac
