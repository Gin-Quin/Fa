import { expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { compareLanguages } from "./run.ts";

const options = { lines: 100, seed: 1, memoryCap: 4000 };

test("web compares both checkers and runs the emitted JS, including multiple modules", () => {
	const directory = mkdtempSync(join(tmpdir(), "fa-compare-web-"));
	try {
		for (const [files, output] of [
			[0, "Hello, world!"],
			[4, "666"],
			[20, "9632"],
		] as const) {
			const { measures } = compareLanguages(directory, files, { ...options, suite: "web" });
			expect(measures.map((m) => m.command)).toEqual([
				"fa check",
				"bun check",
				"Fa web",
				"TypeScript browser",
				"Fa web JS",
				"TypeScript browser JS",
			]);
			for (const row of measures) {
				expect(row.status, row.detail).toBe("ok");
				expect(row.seconds).toBeGreaterThan(0);
			}
			for (const row of measures.slice(-2)) {
				expect(row.checksum).toBe(output);
				expect(row.samples).toHaveLength(5);
				expect(row.seconds).toBe([...row.samples!].sort((a, b) => a - b)[2]);
			}
		}
		const entry = readFileSync(join(directory, "compare-web-20x100-s1/js/main.js"), "utf8");
		expect(entry).toContain("m0020.js");
		expect(entry).not.toContain('.ts"');
	} finally {
		rmSync(directory, { recursive: true, force: true });
	}
}, 60_000);

test("the web entry includes a partial group after 256 module calls", () => {
	const directory = mkdtempSync(join(tmpdir(), "fa-compare-groups-"));
	try {
		const { measures } = compareLanguages(directory, 257, { ...options, lines: 50, suite: "web" });
		for (const row of measures) expect(row.status, row.detail).toBe("ok");
		expect(measures[4]!.checksum).toBe(measures[5]!.checksum);
		const entry = readFileSync(join(directory, "compare-web-257x50-s1/ts/main.ts"), "utf8");
		expect(entry).toContain("subtotal256()");
		expect(entry).toContain("m0257.run(256)");
	} finally {
		rmSync(directory, { recursive: true, force: true });
	}
}, 60_000);

test.skipIf(!["rustc", "gcc", "go", "zig"].every((name) => Bun.which(name)))(
	"the five optimized native executables agree on Hello world and the seeded graph",
	() => {
		const directory = mkdtempSync(join(tmpdir(), "fa-compare-native-"));
		try {
			for (const [files, output] of [
				[0, "Hello, world!"],
				[4, "666"],
			] as const) {
				const { measures } = compareLanguages(directory, files, { ...options, suite: "native" });
				expect(measures.map((m) => m.command)).toEqual(["Fa native", "Rust", "C", "Go", "Zig"]);
				for (const row of measures) {
					expect(row.status, row.detail).toBe("ok");
					expect(row.checksum).toBe(output);
				}
			}
		} finally {
			rmSync(directory, { recursive: true, force: true });
		}
	},
	180_000,
);
