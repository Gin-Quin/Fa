import { afterEach, beforeEach, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { tasks } from "../tasks.ts";

const first =
	"---\nstatus: todo\npriority: P1\nmilestone: alpha\narea: Tasks\ntags: [tasks, native]\nids: ['23']\n---\n# First\n\n---\nDetails\n";
const second =
	"---\r\nstatus: abandoned\r\npriority: P2\r\narea: Calls\r\ntags:\r\n  - native\r\n---\r\n# Second\r\n";
const last =
	"---\nstatus: backlog\npriority: Non classée\nmilestone: next\narea: Tasks\ntags: [tasks, javascript]\n---\n# Last";
let directory: string;

beforeEach(() => {
	directory = mkdtempSync(join(tmpdir(), "fa-tasks-"));
	writeFileSync(join(directory, "A note.md"), last);
	writeFileSync(join(directory, "B.md"), second);
	writeFileSync(join(directory, "C.md"), first);
	writeFileSync(join(directory, "ignore.txt"), "not a note");
});

afterEach(() => rmSync(directory, { recursive: true, force: true }));

test("list shows metadata and paths in priority order, including unranked and abandoned tasks", () => {
	expect(tasks([], directory).trimEnd().split("\n")).toEqual([
		"priority\tstatus\tarea\ttags\tids\tpath",
		"P1\ttodo\tTasks\ttasks,native\t23\tdesign/tasks/C.md",
		"P2\tabandoned\tCalls\tnative\t\tdesign/tasks/B.md",
		"Non classée\tbacklog\tTasks\ttasks,javascript\t\tdesign/tasks/A note.md",
	]);
});

test("list and read combine filters, including secondary tags and repeated priorities", () => {
	const args = ["--tag", "#Native", "--priority", "p2", "--priority=P1"];
	expect(tasks(["read", ...args], directory)).toBe(first + "\n\n" + second);
	expect(tasks(["read", ...args, "--status", "abandoned"], directory)).toBe(second);
	expect(tasks(["read", ...args, "--area", "tasks"], directory)).toBe(first);
	expect(
		tasks(["list", ...args, "--area", "tasks"], directory)
			.trim()
			.split("\n"),
	).toHaveLength(2);
	expect(tasks(["read", "--priority", "Non classée"], directory)).toBe(last);
	expect(tasks(["read", "--tag", "nat"], directory)).toBe("");
});

test("milestones combine with other filters and leave unclassified notes out of matches", () => {
	const args = ["--milestone", "Alpha", "--milestone=next"];
	expect(tasks(["read", ...args], directory)).toBe(first + "\n\n" + last);
	expect(tasks(["list", ...args, "--status", "backlog"], directory)).toBe(
		tasks(["list", "--priority", "Non classée"], directory),
	);
	expect(tasks(["read", "--milestone", "beta"], directory)).toBe("");
});

test("rejects unknown arguments and identifies malformed notes", () => {
	expect(() => tasks(["delete"], directory)).toThrow();
	expect(() => tasks(["read", "--typo"], directory)).toThrow();
	writeFileSync(join(directory, "Broken.md"), "# Missing frontmatter");
	expect(() => tasks([], directory)).toThrow("Broken.md");
	writeFileSync(join(directory, "Broken.md"), first.replace("[tasks, native]", "native"));
	expect(() => tasks([], directory)).toThrow("Broken.md");
	writeFileSync(
		join(directory, "Broken.md"),
		first.replace("milestone: alpha", "milestone: invalid"),
	);
	expect(() => tasks([], directory)).toThrow("Broken.md");
	writeFileSync(join(directory, "Broken.md"), first.replace("ids: ['23']", 'depends-on: "[[B]]"'));
	expect(() => tasks([], directory)).toThrow("depends-on");
});
