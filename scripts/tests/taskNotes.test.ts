import { expect, test } from "bun:test";
import { basename } from "node:path";

import { loadTasks } from "../tasks.ts";

test("the project notes use the statuses and priorities of the board", () => {
	const notes = loadTasks();
	expect(notes.length).toBeGreaterThan(0);
	for (const note of notes) {
		expect(note.priority, note.name).toMatch(/^(P[1-5]|Non classée)$/);
		expect(note.status, note.name).toMatch(/^(backlog|todo|blocked|done|abandoned)$/);
		expect(note.tags.length, note.name).toBeGreaterThan(0);
	}
});

test("prerequisites resolve without cycles and ready or completed work has no open prerequisite", () => {
	const notes = new Map(loadTasks().map((note) => [basename(note.name, ".md"), note]));
	const visited = new Set<string>();

	function visit(name: string, path: string[]) {
		if (visited.has(name)) return;
		const chain = [...path, name];
		const note = notes.get(name);
		if (!note) throw new Error(`Missing task in ${chain.join(" → ")}`);
		if (path.includes(name)) throw new Error(`Dependency cycle in ${chain.join(" → ")}`);
		for (const link of note["depends-on"] ?? []) {
			const target = /^\[\[(.+)\]\]$/.exec(link)?.[1];
			if (!target) throw new Error(`Invalid prerequisite "${link}" in ${name}`);
			visit(target, chain);
			if (note.status === "todo" || note.status === "done") {
				expect(notes.get(target)?.status, `${name} depends on ${target}`).toBe("done");
			}
		}
		visited.add(name);
	}
	for (const name of notes.keys()) visit(name, []);
});
