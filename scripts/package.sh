#!/usr/bin/env bash
# Build from the repository root or install a trusted archive. See packaging.md.
fail() {
	echo "error: $*" >&2
	exit 1
}

# Inspect fixed relative names from the physical tree, including transitive versions.
check_dependencies() (
	export LC_ALL=C
	unset LD_LIBRARY_PATH
	cd -P -- "$1" || exit 1
	shift
	for file do
		raw=$(ldd -v "$file") || fail "Cannot inspect $file"
		# Remove the literal root before a newline in it can create a dependency row.
		shared=false
		while IFS= read -r row; do
			[[ $row != $'\t'*' => not found' ]] || fail "Missing dependencies of $file: $raw"
			if [[ $row == $'\tlibLLVM'*' => '* ]]; then shared=true; fi
		done <<< "${raw//"$PWD/"/./}"
		case ${file##*/} in
			fa|fa-native|bun|libLLVM-*)
				[[ $shared == false ]] || fail "$file requires shared LLVM" ;;
			*)
				library=libLLVM-18.so.18.1
				mapping="$library => $PWD/libexec/../lib/$library"
				[[ $'\n'$raw$'\n' =~ $'\n\t'"$mapping (0x"[[:xdigit:]]+")"$'\n' ]] ||
					fail "$file must load the bundled $library" ;;
		esac
	done
)

[[ ${BASH_SOURCE[0]} == "$0" ]] || return 0
set -euo pipefail
export LC_ALL=C
umask 022

tools=(ld.lld wasm-ld llvm-ar llvm-objcopy)
library=libLLVM-18.so.18.1
bun_hash=f05d28a3862f4b84395c7fa32480b835dd47482e80b7e7a49a115227f0c06083

# Check the same tree before archiving and before moving it into place.
check_tree() (
	cd -P -- "$1"
	[[ -z $(find . ! -type f ! -type d -print -quit) ]] || fail "Expected regular files and directories"
	for file in lib/"$library" licenses/{Fa,Unicode.txt,Bun.md,LLVM.txt,lld.txt,libllvm18,llvm-18,lld-18}; do
		[[ -f $file && -s $file ]] || fail "Missing $file"
	done
	echo "$bun_hash  libexec/bun" | sha256sum --check --status || fail "Expected bun 1.4.5 for Linux x86-64"
	executables=(bin/fa libexec/{fa-native,bun} "${tools[@]/#/libexec/}")
	for file in "${executables[@]}"; do
		[[ -f $file && -x $file ]] || fail "Missing executable $file"
	done
	check_dependencies "$PWD" "${executables[@]}"
	# A parent can pass on setgid or default permissions despite the umask.
	chmod -R u=rwX,go=rX,g-s .
)

stage() {
	scratch=$(mktemp -d -- "$1/.fa.XXXXXXXX")
	trap 'rm -rf -- "$scratch"' EXIT
	physical=$(realpath -e -- "$scratch")
	scratch=$physical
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
		IFS= read -r -d '' parent < <(dirname -z -- "$3")
		stage "$parent"
		mkdir "$scratch/tree"
		tar --force-local --no-same-owner --strip-components=1 -xf "$2" -C "$scratch/tree"
		check_tree "$scratch/tree"
		mv -T -- "$scratch/tree" "$3"
		;;
	*) fail "Usage: $0 build OUTPUT_DIRECTORY | install ARCHIVE NEW_DIRECTORY" ;;
esac
