// Measures the Fa compiler on generated packages (generate.ts): wall time, CPU utilization and peak
// memory of `fa check`, `fa build --target=bun` and `fa build --target=native`, with the phases that
// `--timings` prints. The optional native and web suites compare the same seeded workload
// with other languages. See ../README.md, "Compiler".
//
// bun benchmarks/compiler/run.ts [--suite fa|native|web|all] [--files <hello,n,…>] [--lines <n>] [--seed <n>] [--commands <check,bun,native>]
//                                [--memory-cap <MB>] [--target-share <0..1>] [--compare <file.json>]

import { execFileSync, spawnSync } from "node:child_process";
import {
	appendFileSync,
	existsSync,
	mkdirSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { cpus, loadavg, platform, release } from "node:os";
import { dirname, join, resolve } from "node:path";

import { generate, type GeneratedModule, type GenerateSummary } from "./generate.ts";
import { languages, nativeSources } from "./native.ts";
import { renderTypeScript } from "./paired.ts";

const compilerDirectory = import.meta.dir;
const benchmarksDirectory = dirname(compilerDirectory);
const root = dirname(benchmarksDirectory);
const jsRuns = 5;
const buildDirectory = join(benchmarksDirectory, "build", "compiler");
/** The Fa compiler; `FA_COMPILER` overrides it, to try another build. */
const faCompiler = process.env.FA_COMPILER ?? join(root, "target", "release", "fa");

const commands = {
	check: (project: string) => ["check", project],
	bun: (project: string, output: string) => [
		"build",
		project,
		"--target=bun",
		"--minify=false",
		`--output=${output}`,
	],
	native: (project: string, output: string) => [
		"build",
		project,
		"--target=native",
		`--output=${output}`,
	],
} as const;
type CommandName = keyof typeof commands;

type Suite = "fa" | "native" | "web" | "all";

type Status = "mismatch" | "ok" | "errors" | "out of memory" | "failed" | "unsupported";

type Measure = {
	files: number;
	lines: number;
	command: string;
	checksum?: string;
	samples?: number[];
	status: Status;
	/** The last lines of stderr, for a status other than "ok". */
	detail?: string;
	/** Wall-clock time, in seconds. */
	seconds?: number;
	/** (user + system) / wall: the cores used on average. */
	cpu?: number;
	/** Peak resident set size, in bytes. */
	peakBytes?: number;
	/** The phases of `--timings`, in milliseconds. */
	phases?: Record<string, number>;
	/** The other lines of `--timings` (units, types, trees). */
	sizes?: Record<string, string>;
};

type Results = {
	suite: Suite;
	versions?: Record<string, string>;
	date: string;
	machine: { platform: string; release: string; cpu: string; cores: number };
	/** The load average (1, 5, 15 minutes) when the run started: other work skews the times. */
	load: number[];
	compiler: string;
	seed: number;
	memoryCapMegabytes: number;
	targetShare: number;
	packages: GenerateSummary[];
	measures: Measure[];
};

type Options = {
	suite: Suite;
	files: number[];
	lines: number;
	seed: number;
	commands: CommandName[];
	memoryCap: number;
	/** The share of generated files that read `std.build.target`. */
	targetShare: number;
	compare?: string;
};

function parseOptions(argumentList: string[]): Options {
	const options: Options = {
		suite: "fa",
		files: [100, 1000, 2000],
		lines: 500,
		seed: 1,
		commands: ["check", "bun", "native"],
		memoryCap: 4000,
		targetShare: 0.05,
	};
	for (let index = 0; index < argumentList.length; index++) {
		const argument = argumentList[index]!;
		const value = () => {
			const next = argumentList[++index];
			if (next === undefined) fail(`${argument} needs a value`);
			return next;
		};
		if (argument === "--suite") {
			const suite = value();
			if (suite !== "native" && suite !== "web" && suite !== "all" && suite !== "fa")
				fail("expected --suite fa, native, web or all");
			options.suite = suite;
		} else if (argument === "--files") {
			options.files = value()
				.split(",")
				.map((text) => (text === "hello" ? 0 : positiveInteger(text, argument)));
		} else if (argument === "--lines") options.lines = positiveInteger(value(), argument);
		else if (argument === "--seed") options.seed = positiveInteger(value(), argument);
		else if (argument === "--memory-cap") options.memoryCap = positiveInteger(value(), argument);
		else if (argument === "--target-share") {
			options.targetShare = Number(value());
			if (!(options.targetShare >= 0 && options.targetShare <= 1)) {
				fail("--target-share expects a number from 0 to 1");
			}
		} else if (argument === "--commands") {
			options.commands = value()
				.split(",")
				.map((name) => {
					if (!(name in commands)) fail(`unknown command ${name}: check, bun or native`);
					return name as CommandName;
				});
		} else if (argument === "--compare") options.compare = resolve(value());
		else if (argument === "--help" || argument === "-h") {
			console.log(
				"Usage: bun benchmarks/compiler/run.ts [--suite fa|native|web|all] [--files <hello,n,…>] [--lines <n>] [--seed <n>] [--commands <check,bun,native>] [--memory-cap <MB>] [--target-share <0..1>] [--compare <file.json>]",
			);
			process.exit(0);
		} else fail(`unknown argument ${argument}`);
	}
	if (options.suite !== "fa") {
		if (argumentList.includes("--commands") || argumentList.includes("--target-share"))
			fail("--commands and --target-share apply only to --suite fa");
		options.targetShare = 0;
		if (!argumentList.includes("--files")) options.files.unshift(0);
	} else if (options.files.includes(0)) fail("hello requires --suite native, web or all");
	return options;
}

function positiveInteger(text: string, option: string): number {
	const value = Number(text);
	if (!Number.isInteger(value) || value < 1) fail(`${option} expects a positive integer`);
	return value;
}

function fail(message: string): never {
	console.error(`error: ${message}`);
	process.exit(1);
}

function lastLines(text: string, count = 3): string {
	return text.trim().split("\n").slice(-count).join("\n");
}

/** Reads the report of `/usr/bin/time -v`. */
function parseTime(report: string) {
	const field = (name: string) =>
		report
			.split("\n")
			.find((line) => line.trim().startsWith(name))
			?.split(/:\s+/)
			.slice(1)
			.join(":")
			.trim();
	const wall = field("Elapsed (wall clock) time (h:mm:ss or m:ss)") ?? "0";
	const seconds = wall
		.split(":")
		.map(Number)
		.reduce((total, part) => total * 60 + part, 0);
	const user = Number(field("User time (seconds)") ?? 0);
	const system = Number(field("System time (seconds)") ?? 0);
	const peakKilobytes = Number(field("Maximum resident set size (kbytes)") ?? 0);
	const signal = report.match(/Command terminated by signal (\d+)/)?.[1];
	return {
		seconds,
		cpuSeconds: user + system,
		cpu: seconds > 0 ? (user + system) / seconds : 0,
		peakKilobytes,
		signal,
	};
}

/** Reads the lines of `--timings`: `phase <name> <ms> ms`, and the others by their first word. */
function parseTimings(stderr: string) {
	const phases: Record<string, number> = {};
	const sizes: Record<string, string> = {};
	let inside = false;
	for (const line of stderr.split("\n")) {
		if (line.startsWith("timings: ")) {
			inside = true;
			continue;
		}
		if (!inside || !line.startsWith("  ")) continue;
		const phase = line.match(/^\s+phase (.+?)\s+([\d.]+) ms/);
		if (phase) phases[phase[1]!] = Number(phase[2]);
		else {
			const [key, ...rest] = line.trim().split(" ");
			if (key === "largest") sizes.largest = rest.slice(1).join(" ");
			else if (key === "peak") sizes.peak = rest.slice(1).join(" ");
			else sizes[key!] = rest.join(" ");
		}
	}
	return { phases, sizes };
}

/** Runs one command under `/usr/bin/time -v` and a virtual memory cap. */
function measure(
	command: string,
	argv: string[],
	output: string,
	options: Pick<Options, "suite" | "lines" | "memoryCap">,
	files: number,
): Measure {
	const report = join(output, "time.txt");
	mkdirSync(output, { recursive: true });
	rmSync(report, { force: true });
	const script = `ulimit -v ${options.memoryCap * 1024} && exec /usr/bin/time -v -o "$0" "$@"`;
	const start = performance.now();
	const result = spawnSync("bash", ["-c", script, report, ...argv], {
		encoding: "utf8",
		maxBuffer: 1 << 28,
	});
	const elapsed = (performance.now() - start) / 1000;
	const stderr = result.stderr ?? "";
	const time = existsSync(report) ? parseTime(readFileSync(report, "utf8")) : undefined;
	const base = { files, lines: files ? options.lines : 1, command };
	const { phases, sizes } = parseTimings(stderr);
	const measured = {
		seconds: options.suite === "fa" ? time?.seconds : elapsed,
		cpu: time && (options.suite === "fa" ? time.cpu : time.cpuSeconds / elapsed),
		peakBytes: time ? time.peakKilobytes * 1024 : undefined,
		phases,
		sizes,
	};
	if (result.status === 0) return { ...base, status: "ok", ...measured };
	const plain = stderr.replace(/timings: [\s\S]*$/, "");
	const detail =
		result.error?.message ?? lastLines([result.stdout, plain].filter(Boolean).join("\n"));
	// the compile-time evaluation thread reserves a 1 GiB stack, which the cap can refuse first
	const outOfMemory =
		/memory allocation of \d+ bytes failed|out of memory|Cannot allocate memory|evaluation thread can.t be started/i;
	if (outOfMemory.test(stderr)) {
		return { ...base, status: "out of memory", detail, ...measured };
	}
	if (/compiles one standalone file for now|built without LLVM/.test(stderr)) {
		return { ...base, status: "unsupported", detail: lastLines(plain, 1) };
	}
	if (result.status === 1 && /error\[/.test(stderr) && time?.signal === undefined) {
		return { ...base, status: "errors", detail, ...measured };
	}
	return {
		...base,
		status: "failed",
		detail: time?.signal ? `signal ${time.signal}: ${detail}` : detail,
		...measured,
	};
}

function formatSeconds(seconds: number | undefined): string {
	return seconds === undefined
		? ""
		: seconds < 1
			? `${(seconds * 1000).toFixed(2)} ms`
			: `${seconds.toFixed(2)} s`;
}

function formatBytes(bytes: number | undefined): string {
	return bytes === undefined ? "" : `${Math.round(bytes / 1e6)} MB`;
}

function delta(current: number | undefined, previous: number | undefined): string {
	if (current === undefined || previous === undefined || previous === 0) return "";
	const change = ((current - previous) / previous) * 100;
	return ` (${change >= 0 ? "+" : ""}${change.toFixed(0)}%)`;
}

function phaseSummary(measure: Measure): string {
	const phases = measure.phases ?? {};
	const shown = ["parse", "analysis", "generation", "write", "llvm"]
		.filter((name) => phases[name] !== undefined)
		.map((name) => `${name} ${(phases[name]! / 1000).toFixed(2)}`);
	return shown.join(", ");
}

function printTable(results: Results, previous?: Results) {
	const rows = [
		["Files", "Command", "Status", "Wall", "CPU", "CPU time", "Peak RSS", "Phases (s)"],
		...results.measures.map((measure) => {
			const before =
				previous?.seed === results.seed && measure.status === "ok"
					? previous.measures.find(
							(other) =>
								other.files === measure.files &&
								other.lines === measure.lines &&
								other.command === measure.command &&
								other.status === "ok",
						)
					: undefined;
			return [
				measure.files ? `${measure.files.toLocaleString("en-US")} × ${measure.lines}` : "hello",
				results.suite !== "fa"
					? measure.command
					: measure.command === "check"
						? "fa check"
						: `fa build --target=${measure.command}`,
				measure.status,
				formatSeconds(measure.seconds) + delta(measure.seconds, before?.seconds),
				measure.cpu === undefined ? "" : `${measure.cpu.toFixed(2)} cores`,
				// user + system: steadier than the wall time on a busy machine
				measure.cpu === undefined || measure.seconds === undefined
					? ""
					: formatSeconds(measure.cpu * measure.seconds),
				formatBytes(measure.peakBytes) + delta(measure.peakBytes, before?.peakBytes),
				phaseSummary(measure),
			];
		}),
	];
	const widths = rows[0]!.map((_, column) => Math.max(...rows.map((row) => row[column]!.length)));
	for (const [index, row] of rows.entries()) {
		console.log(row.map((cell, column) => cell.padEnd(widths[column]!)).join("  "));
		if (index === 0) console.log(widths.map((width) => "-".repeat(width)).join("  "));
	}
	const notes = results.measures.filter((measure) => measure.detail);
	for (const measure of notes) {
		console.log(
			`\n${measure.files} files, ${measure.command}: ${measure.status}\n${measure.detail}`,
		);
	}
	const sized = results.measures.filter(
		(measure) => results.suite === "fa" && measure.sizes?.units,
	);
	if (sized.length > 0) console.log("");
	for (const measure of sized) {
		const sizes = measure.sizes!;
		console.log(
			`${measure.files} files, ${measure.command}: units ${sizes.units}; types ${sizes.types}; trees ${sizes.trees}`,
		);
	}
}

function toolVersions(suite: Suite) {
	const versions: Record<string, string> = { bun: Bun.version };
	if (suite !== "web") {
		for (const [name, flag] of [
			["rustc", "--version"],
			["gcc", "--version"],
			["go", "version"],
			["zig", "version"],
		]) {
			const result = spawnSync(name, [flag], { encoding: "utf8" });
			versions[name] = result.status === 0 ? result.stdout.split("\n")[0] : "missing";
		}
	}
	return versions;
}

// Measure loading and evaluating the emitted modules in a fresh JS engine,
// excluding Bun process startup. A new process avoids the ESM module cache.
function runJS(file: string) {
	const script = `const start = performance.now();
await import(${JSON.stringify(file)});
console.error(performance.now()-start);`;
	const result = spawnSync(process.execPath, ["-e", script], { encoding: "utf8" });
	const ms = Number.parseFloat(result.stderr?.trim());
	if (result.status !== 0 || !Number.isFinite(ms))
		throw new Error(lastLines(result.stderr || String(result.error)));
	return { stdout: result.stdout, seconds: ms / 1000 };
}

export function compareLanguages(
	directory: string,
	files: number,
	options: Pick<Options, "suite" | "lines" | "seed" | "memoryCap">,
) {
	const results: Pick<Results, "packages" | "measures"> = { packages: [], measures: [] };
	const { suite, lines, seed } = options;
	const root = join(directory, `compare-${suite}-${files}x${lines}-s${seed}`);
	rmSync(root, { recursive: true, force: true });
	const fa = join(root, "fa");
	const ts = join(root, "ts");
	const modules: GeneratedModule[] = [];
	const input = files ? fa : join(fa, "hello.fa");
	console.error(files ? `${files} × ${lines} lines` : "Hello world");
	if (files) {
		results.packages.push(
			generate(
				{ files, lines, seed, output: fa, targetShare: 0, tests: 0, errors: 0, cycle: true },
				modules,
			),
		);
		if (suite !== "native") renderTypeScript(fa, ts, false, true);
	} else {
		mkdirSync(fa, { recursive: true });
		writeFileSync(input, 'console.log("Hello, world!")\n');
		if (suite !== "native") {
			mkdirSync(ts);
			writeFileSync(join(ts, "main.ts"), 'console.log("Hello, world!");\n');
			writeFileSync(
				join(ts, "tsconfig.json"),
				JSON.stringify({
					compilerOptions: { strict: true, noEmit: true, types: [], skipLibCheck: true },
				}),
			);
		}
	}
	const run = (name: string, argv: string[]) => {
		console.error(`  ${name}…`);
		const row = measure(name, argv, root, options, files);
		results.measures.push(row);
		return row;
	};
	let expected = files ? undefined : "Hello, world!\n";
	function verify(row: Measure, stdout: string) {
		if (expected === undefined && /^\d+\n$/.test(stdout)) expected = stdout;
		row.checksum = stdout.trim();
		if (stdout !== expected) {
			row.status = "mismatch";
			row.detail = `expected ${JSON.stringify(expected)}, got ${JSON.stringify(stdout)}`;
		}
	}
	const out = join(root, "out");
	const build = (target: string, flags: string[]) => [
		faCompiler,
		"build",
		input,
		"--target=" + target,
		"--output=" + out,
		...flags,
		"--timings",
	];
	if (suite !== "web") {
		nativeSources(root, modules);
		function compile(name: string, argv: string[], bin: string) {
			const row = run(name, argv);
			if (row.status !== "ok") return;
			const result = spawnSync(bin, [], { encoding: "utf8" });
			if (result.status !== 0) {
				row.status = "failed";
				row.detail = result.error?.message ?? lastLines(result.stderr);
			} else verify(row, result.stdout);
		}
		compile("Fa native", build("native", ["-O3"]), join(out, "native", "main"));
		for (const language of languages) {
			const dir = join(root, language);
			const bin = join(dir, "main");
			const sources = (ext: string) =>
				readdirSync(dir)
					.filter((f) => f.endsWith(ext))
					.sort()
					.map((f) => join(dir, f));
			switch (language) {
				case "rust":
					compile(
						"Rust",
						["rustc", "--edition=2024", "-C", "opt-level=3", join(dir, "main.rs"), "-o", bin],
						bin,
					);
					break;
				case "c":
					compile("C", ["gcc", "-O3", ...sources(".c"), "-o", bin], bin);
					break;
				case "go": {
					// Keep the cached standard library, force a new action for the main package.
					const main = join(dir, "main.go");
					appendFileSync(main, `// build ${crypto.randomUUID()}\n`);
					compile("Go", ["go", "build", "-o", bin, ...sources(".go")], bin);
					break;
				}
				case "zig":
					compile(
						"Zig",
						["zig", "build-exe", join(dir, "main.zig"), "-O", "ReleaseFast", "-femit-bin=" + bin],
						bin,
					);
					break;
			}
		}
	}
	if (suite === "native") return results;
	run("fa check", [faCompiler, "check", input, "--timings"]);
	run("bun check", [process.execPath, "check", "--no-script", "-p", ts]);
	const faBuild = run("Fa web", build("web", ["--minify=false"]));
	const js = join(root, "js");
	const sources = [join(ts, "main.ts")];
	if (files)
		for (const name of readdirSync(join(ts, "library")).sort())
			sources.push(join(ts, "library", name));
	const tsBuild = run("TypeScript browser", [
		process.execPath,
		"build",
		"--target=browser",
		"--no-bundle",
		"--root=" + ts,
		"--outdir=" + js,
		...sources,
	]);
	const programs = [
		{ build: faBuild, file: join(out, "web", "main.js") },
		{ build: tsBuild, file: join(js, "main.js") },
	];
	const executions = programs.map(({ build, file }) => {
		const row: Measure = {
			files,
			lines: build.lines,
			command: build.command + " JS",
			status: build.status === "ok" ? "ok" : "failed",
			samples: [],
		};
		if (row.status !== "ok") row.detail = "build failed";
		results.measures.push(row);
		return { row, file };
	});
	for (let i = 0; i < jsRuns; i++) {
		for (const { row, file } of executions) {
			if (row.status !== "ok") continue;
			try {
				const result = runJS(file);
				verify(row, result.stdout);
				row.samples!.push(result.seconds);
			} catch (e) {
				row.status = "failed";
				row.detail = String(e);
			}
		}
		executions.reverse();
	}
	for (const { row } of executions) {
		if (row.status === "ok")
			row.seconds = [...row.samples!].sort((a, b) => a - b)[Math.floor(jsRuns / 2)];
	}
	return results;
}

function main() {
	const options = parseOptions(process.argv.slice(2));
	if (!existsSync(faCompiler)) {
		fail(`${faCompiler} is missing: build it with \`cargo build --release --bin fa\``);
	}
	const previous =
		options.compare === undefined
			? undefined
			: (JSON.parse(readFileSync(options.compare, "utf8")) as Results);
	const date = new Date().toISOString().slice(0, 10);
	const results: Results = {
		suite: options.suite,
		date,
		machine: {
			platform: platform(),
			release: release(),
			cpu: cpus()[0]?.model ?? "unknown",
			cores: cpus().length,
		},
		load: loadavg().map((load) => Math.round(load * 100) / 100),
		compiler: (() => {
			try {
				return execFileSync("git", ["rev-parse", "--short", "HEAD"], {
					cwd: root,
					encoding: "utf8",
				}).trim();
			} catch {
				return "unknown";
			}
		})(),
		seed: options.seed,
		memoryCapMegabytes: options.memoryCap,
		targetShare: options.targetShare,
		packages: [],
		measures: [],
	};
	if (options.suite !== "fa") {
		results.versions = toolVersions(options.suite);
		if (options.suite !== "web" && results.versions.go !== "missing") {
			// Avoid charging the first case for a fresh Go standard library.
			const warmup = spawnSync("go", ["build", "fmt"], { encoding: "utf8" });
			if (warmup.status !== 0) fail("go build fmt: " + warmup.stderr);
		}
	}
	for (const files of options.files) {
		if (options.suite !== "fa") {
			const comparison = compareLanguages(buildDirectory, files, options);
			results.packages.push(...comparison.packages);
			results.measures.push(...comparison.measures);
			continue;
		}
		const project = join(buildDirectory, `${files}x${options.lines}-s${options.seed}`);
		const summary = generate({
			files,
			lines: options.lines,
			seed: options.seed,
			targetShare: options.targetShare,
			errors: 0,
			cycle: true,
			tests: 0,
			output: project,
		});
		results.packages.push(summary);
		console.error(
			`generated ${files} files × ${options.lines} lines (${(summary.bytes / 1e6).toFixed(1)} MB)`,
		);
		for (const command of options.commands) {
			const output = join(buildDirectory, `${files}x${options.lines}-s${options.seed}.${command}`);
			rmSync(output, { recursive: true, force: true });
			console.error(`  ${command}…`);
			results.measures.push(
				measure(
					command,
					[faCompiler, ...commands[command](project, join(output, "out")), "--timings"],
					output,
					options,
					files,
				),
			);
		}
	}
	const resultsDirectory = join(benchmarksDirectory, "results");
	mkdirSync(resultsDirectory, { recursive: true });
	const file = join(
		resultsDirectory,
		`compiler-${options.suite === "fa" ? "" : options.suite + "-"}${date}.json`,
	);
	writeFileSync(file, `${JSON.stringify(results, null, "\t")}\n`);
	printTable(results, previous);
	if (options.suite !== "fa" && results.measures.some((m) => m.status !== "ok"))
		process.exitCode = 1;
	console.log(
		`\nload average at the start: ${results.load.join(", ")} (${results.machine.cores} cores)`,
	);
	console.log(`\nwrote ${file}`);
}

if (import.meta.main) main();
