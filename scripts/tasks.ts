import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

const milestones = ["alpha", "beta", "release", "next"];
const usage = `just tasks [list|read] [--status VALUE] [--priority VALUE] [--milestone VALUE] [--tag VALUE] [--area VALUE]
List matching tasks as TSV or read their full Markdown, ordered by priority then name.
Filters ignore case. Different filters combine with AND, repeated values with OR.
Milestones are ${milestones.join(", ")}.
Use --priority "Non classée" for unranked tasks.`;

type Task = {
	status: string;
	priority: string;
	milestone?: string;
	area: string;
	tags: string[];
	ids?: string[];
	"depends-on"?: string[];
};

function stringList(value: unknown) {
	return Array.isArray(value) && value.every((item) => typeof item === "string");
}

function load(directory: string, name: string) {
	const text = readFileSync(join(directory, name), "utf8");
	const match = /^---\r?\n([\s\S]*?)\r?\n---\r?$/m.exec(text);
	try {
		if (!match || match.index !== 0) throw new Error("Missing YAML frontmatter");
		const data = Bun.YAML.parse(match[1]) as Task;
		if (data.milestone !== undefined && !milestones.includes(data.milestone)) {
			throw new Error(`Expected milestone to be one of ${milestones.join(", ")}`);
		}
		if (data["depends-on"] !== undefined && !stringList(data["depends-on"])) {
			throw new Error("Expected depends-on to be a list of task links");
		}
		if (
			![data.status, data.priority, data.area].every((v) => typeof v === "string") ||
			!stringList(data.tags) ||
			(data.ids !== undefined && !stringList(data.ids))
		) {
			throw new Error("Expected status, priority, area, tags (list) and optional ids (list)");
		}
		return { ...data, name, text };
	} catch (error) {
		throw new Error(`${name}: ${error}`);
	}
}

function matches(filter: string[] | undefined, values: string[]) {
	return !filter || filter.some((f) => values.some((v) => v.toLowerCase() === f.toLowerCase()));
}

export function loadTasks(directory = join(import.meta.dir, "../design/tasks")) {
	return readdirSync(directory)
		.filter((name) => name.endsWith(".md"))
		.map((name) => load(directory, name));
}

export function tasks(args: string[], directory?: string) {
	const filter = { type: "string", multiple: true } as const;
	const { values, positionals } = parseArgs({
		args,
		allowPositionals: true,
		options: {
			status: filter,
			priority: filter,
			milestone: filter,
			tag: filter,
			area: filter,
			help: { type: "boolean", short: "h" },
		},
	});
	if (values.help) return usage + "\n";
	const [command = "list"] = positionals;
	if (positionals.length > 1 || !["list", "read"].includes(command)) throw new Error(usage);

	const tags = values.tag?.map((t) => t.replace(/^#/, ""));
	const selected = loadTasks(directory)
		.filter(
			(t) =>
				matches(values.status, [t.status]) &&
				matches(values.priority, [t.priority]) &&
				matches(values.milestone, t.milestone ? [t.milestone] : []) &&
				matches(values.area, [t.area]) &&
				matches(tags, t.tags),
		)
		.sort((a, b) => rank(a.priority) - rank(b.priority) || a.name.localeCompare(b.name, "en"));

	if (command === "read") return selected.map((t) => t.text).join("\n\n");
	const rows = selected.map((t) =>
		[
			t.priority,
			t.status,
			t.area,
			t.tags.join(","),
			t.ids?.join(",") ?? "",
			`design/tasks/${t.name}`,
		].join("\t"),
	);
	return ["priority\tstatus\tarea\ttags\tids\tpath", ...rows].join("\n") + "\n";
}

function rank(priority: string) {
	return /^P[1-5]$/.test(priority) ? Number(priority[1]) : 6;
}

if (import.meta.main) {
	try {
		await Bun.write(Bun.stdout, tasks(Bun.argv.slice(2)));
	} catch (error) {
		if (error instanceof Error && "code" in error && error.code === "EPIPE") process.exit(0);
		console.error(error instanceof Error ? error.message : error);
		process.exitCode = 1;
	}
}
