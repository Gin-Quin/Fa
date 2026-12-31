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

# Run every test of the workspace: `just test`, `just test -p fa-parser`
test *arguments:
    cargo test --workspace {{ arguments }}

# Build the compiler written in Fa with itself: `just bootstrap`, `just bootstrap --seed <folder>`
bootstrap *arguments:
    scripts/bootstrap.sh {{ arguments }}

# Work on the compiler written in Fa with its last build: `just self check checker`
[positional-arguments]
self *arguments:
    @scripts/self.sh "$@"

# Format the JavaScript, TypeScript and Svelte code (Rust: `cargo fmt --all`)
fmt:
    bun fmt

# Check the formatting, types and lints of the JavaScript, TypeScript and Svelte code
check:
    bun fmt --check
    cd packages/website && bun run check && bun run check:snippets

# Build the website
build-website:
    cd packages/website && bun run build

parse file="packages/parser/src/tests/fixtures/long-file.fa":
    @echo "Parsing file: {{ file }}"
    @bun -e 'const { spawnSync } = require("node:child_process"); const start = process.hrtime.bigint(); const result = spawnSync("target/release/fa-parser", ["{{ file }}"], { stdio: "inherit" }); if (result.status !== 0) { process.exit(result.status ?? 1); } const end = process.hrtime.bigint(); const elapsedUs = (end - start) / 1_000n; console.log(`Elapsed (us): ${elapsedUs}`);'
