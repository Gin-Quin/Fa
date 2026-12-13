#!/usr/bin/env bash
# Exercise the real discovery, dispatch and verdict checks without LLVM or Valgrind.
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{scripts,bin,packages/{analyzer/tests/cases,cli/tests/programs,codegen-llvm/tests/{programs,expected-skips}}}
cp "$(dirname "$0")/../valgrind-fixtures.sh" "$tmp/scripts/"
cd "$tmp"
touch packages/codegen-llvm/tests/expected-skips/native.txt
export PATH="$tmp/bin:$PATH"
cat > bin/taskset <<'SH'
#!/usr/bin/env bash
shift 2
if [[ $1 == xargs ]]; then
	case $MODE in
		interrupt) exit 125 ;;
		missing) exit 0 ;;
	esac
fi
exec "$@"
SH
cat > bin/cargo <<'SH'
#!/usr/bin/env bash
printf '{"name":"build","executable":"%s/bin/build"}\n' "$PWD"
SH
cat > bin/build <<'SH'
#!/usr/bin/env bash
case $MODE in
	timeout) exit 124 ;;
	crash) exit 101 ;;
	refusal) echo 'error[TY040]' >&2; exit 1 ;;
esac
output=${!#}
program="${output#--output=}/$(basename "$1" .fa)"
touch "$program"
chmod +x "$program"
SH
cat > bin/valgrind <<'SH'
#!/usr/bin/env bash
[[ $PWD == */packages/cli ]] || exit 127
case $MODE in
	run-timeout) exit 124 ;;
	killed) exit 137 ;;
	annotated) exit 101 ;;
esac
exit 0
SH
chmod +x bin/*
fixture=packages/cli/tests/programs/sample.fa
echo '-- prints: hello' > "$fixture"
check() {
	local status=0
	MODE=$1 scripts/valgrind-fixtures.sh -O0 "${4:-sample}" > log 2>&1 || status=$?
	if [[ $status != "$2" ]] || ! grep -Fq "$3" log; then
		echo "unexpected result for $1 (status $status)" >&2
		cat log >&2
		exit 1
	fi
}
check pass 0 clean
check empty 1 'no fixtures matched' absent
check interrupt 1 'worker failed'
check missing 1 'incomplete fixture results'
check run-timeout 1 timeout
check killed 1 unexpected-exit
check refusal 1 build-failed
echo '-- error: TY040' >> "$fixture"
check refusal 0 not-built
check timeout 1 build-timeout
check crash 1 build-failed
echo '-- exit: 101' >> "$fixture"
check annotated 0 clean
check pass 1 unexpected-exit
mv "$fixture" packages/cli/tests/programs/overflow-javascript.fa
check pass 0 clean overflow-javascript
