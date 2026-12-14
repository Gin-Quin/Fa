# Display all available commands
help:
    just --list

# alias for install
i: install

# Install dependencies for all packages
install:
    @for dir in packages/*; do \
    	if [ -f "$dir/package.json" ]; then \
    		echo "\n📦 Installing dependencies for $dir"; \
    		cd "$dir" && bun i && cd ../../; \
    	elif [ -f "$dir/Cargo.toml" ]; then \
    		echo "\n📦 Installing dependencies for $dir"; \
    		cd "$dir" && cargo build && cd ../../; \
    	fi \
    done

# Download and extract LLVM 18 and lld into ~/.local/llvm18 (no root needed, Debian/Ubuntu)
setup-llvm:
    ./scripts/setup-llvm.sh

# Run dev for a specific package
dev package:
    @if [ "{{ package }}" = "website" ] || [ "{{ package }}" = "site" ]; then \
    	cd packages/website && bun run dev; \
    else \
    	echo "❌ Invalid package: {{ package }}"; \
    fi

# List or read filtered task notes (just tasks --help)
[positional-arguments]
tasks *arguments:
    @bun scripts/tasks.ts "$@"

# Run every test of the workspace, the test binaries concurrently (`FA_TEST_JOBS` at once, default 3)
test *arguments:
    scripts/test-workspace.sh {{ arguments }}

# Format the JavaScript, TypeScript and Svelte code (Rust: `cargo fmt --all`)
fmt:
    bun fmt

# Check the formatting, types and lints of the JavaScript, TypeScript and Svelte code
check:
    bun fmt --check
    cd packages/website && bun run check && bun run check:snippets
    cd packages/benchmark-typescript && bun check

# Build the website
build-website:
    cd packages/website && bun run build

# Run the Fa vs Rust benchmarks: `just bench`, `just bench fib`, `just bench --quick` (see benchmarks/README.md)
bench *arguments:
    bun benchmarks/run.ts {{ arguments }}

# Measure the compiler on generated packages: `just bench-compiler`, `just bench-compiler --files 100` (see benchmarks/README.md)
bench-compiler *arguments:
    bun benchmarks/compiler/run.ts {{ arguments }}

parse file="packages/parser/src/tests/fixtures/long-file.fa":
    @echo "Parsing file: {{ file }}"
    @bun -e 'const { spawnSync } = require("node:child_process"); const start = process.hrtime.bigint(); const result = spawnSync("target/release/fa-parser", ["{{ file }}"], { stdio: "inherit" }); if (result.status !== 0) { process.exit(result.status ?? 1); } const end = process.hrtime.bigint(); const elapsedUs = (end - start) / 1_000n; console.log(`Elapsed (us): ${elapsedUs}`);'

parse_ts:
    @cd packages/benchmark-typescript && bun run benchmark
