// Scores the code blocks of the article "How to design a programming language: the syntax"
// with the formula of the article, and checks that the tables of the article hold these scores.
//
//   bun scripts/syntaxScore.ts            checks the article
//   bun scripts/syntaxScore.ts --print    prints the tables, and the special characters of each block

import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const ARTICLE = resolve(
	import.meta.dir,
	"../articles/how-to-design-a-programming-language-the-syntax.md",
);

const LANGUAGES: Record<string, string> = {
	fa: "Fa",
	ts: "TypeScript",
	go: "Go",
	rust: "Rust",
	tsx: "React",
	svelte: "Svelte",
	flutter: "Flutter",
	dioxus: "Dioxus",
};

/**
 * The abbreviations that count, in lowercase. An identifier is cut into words first:
 * `map_err` holds `err`, and `useState` holds none.
 * The ones shared by most languages are tolerated, and are not in this list:
 * `const`, `int`, `bool`, `enum`, `struct`, `async`, `id`, `min`, `max`.
 */
const ABBREVIATIONS = new Set(
	`fn func fun def impl mut pub str vec len fmt err iter dyn ptr ref
	println printf sprintf errorf atoi itoa strconv powi lang init rsx
	f32 f64 i8 i16 i32 i64 u8 u16 u32 u64 usize isize
	props ctx cfg args argv env src dst idx tmp num val obj msg req res btn`.split(/\s+/),
);

/**
 * The operators of each block: the special characters it uses, once per meaning.
 * This is the only part counted by hand. `measure` checks that every special character
 * of a block is listed here, and that nothing listed is missing from the block.
 */
const OPERATORS: Record<string, string[]> = {
	"1 Fa": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		": type",
		"= value of a name",
		"=> function body",
		"<> generic arguments",
		", separator",
		". member",
		"* multiplication",
		"> comparison",
	],
	"1 TypeScript": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		": type",
		"; end of a statement",
		"= value of a name",
		"=> function body",
		"[] array type",
		", separator",
		". member",
		"+ addition",
		"* multiplication",
		"> comparison",
	],
	"1 Go": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		"[] array type",
		":= declaration",
		"= value of a name",
		"+= addition to a value",
		", separator",
		". member",
		"* multiplication",
		"> comparison",
	],
	"1 Rust": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		": type",
		", separator",
		"& reference",
		"[] array type",
		"-> return type",
		"<> generic arguments",
		"|| parameters of a closure",
		". member",
		"* multiplication",
		"> comparison",
	],
	"2 Fa": [
		"{} fields",
		"{} block",
		"{} interpolation",
		"() list of parameters or arguments",
		": type",
		"= value of a name",
		"=> function body",
		"<> generic arguments",
		", separator",
		". member",
		'"" string',
	],
	"2 TypeScript": [
		"{} block",
		"() list of parameters or arguments",
		"() condition of a statement",
		": type",
		"; end of a statement",
		"= value of a name",
		"=== equality",
		"! negation",
		"<> generic arguments",
		", separator",
		". member",
		'"" string',
		"`` template string",
		"${} interpolation",
	],
	"2 Go": [
		"{} block",
		"() list of parameters or arguments",
		"[] map type",
		"[] index",
		":= declaration",
		"= value of a name",
		"!= difference",
		"! negation",
		", separator",
		". member",
		'"" string',
		"% format verb",
	],
	"2 Rust": [
		"{} fields",
		"{} block",
		"{} interpolation",
		"() list of parameters or arguments",
		": type",
		": value of a field",
		"= value of a name",
		", separator",
		"; end of a statement",
		"& reference",
		"-> return type",
		"<> generic arguments",
		":: path",
		"? propagation of an error",
		"|| parameters of a closure",
		"! macro call",
		". member",
		'"" string',
	],
	"3 Fa": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		": type",
		"= value of a name",
		"=> function body",
		"=> branch",
		", separator",
		". member",
		"* multiplication",
		"** power",
	],
	"3 TypeScript": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		"() condition of a statement",
		": type",
		": end of a case",
		"; end of a statement",
		"= value of a name",
		"| union",
		". member",
		"* multiplication",
		"** power",
		'"" string',
	],
	"3 Go": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		"() type assertion",
		": end of a case",
		":= declaration",
		", separator",
		". member",
		"* multiplication",
	],
	"3 Rust": [
		"{} fields",
		"{} block",
		"() list of parameters or arguments",
		": type",
		", separator",
		"& reference",
		"-> return type",
		"=> branch",
		":: path",
		". member",
		"* multiplication",
	],
	"4 Fa": [
		"{} block",
		"{} fields",
		"{} interpolation",
		"() list of parameters or arguments",
		": type",
		"= value of a name",
		"=> function body",
		"+= addition to a value",
		"* multiplication",
		", separator",
		". member",
		"- child component",
		'"" string',
	],
	"4 React": [
		"{} block",
		"{} fields",
		"{} expression in a tag",
		"() list of parameters or arguments",
		"() grouping",
		"[] destructuring",
		"[] array",
		": type",
		"? optional field",
		"= value of a name",
		"=> function body",
		"; end of a statement",
		", separator",
		". member",
		"+ addition",
		"* multiplication",
		"</> tag",
		'"" string',
		"`` template string",
		"${} interpolation",
	],
	"4 Svelte": [
		"{} block",
		"{} fields",
		"{} expression in a tag",
		"() list of parameters or arguments",
		"() grouping",
		": type",
		"? optional field",
		"= value of a name",
		"=> function body",
		"; end of a statement",
		". member",
		"++ increment",
		"* multiplication",
		"$ rune",
		"</> tag",
		'"" string',
		"`` template string",
		"${} interpolation",
	],
	"4 Flutter": [
		"{} block",
		"{} named parameters",
		"() list of parameters or arguments",
		"[] list",
		"<> generic arguments",
		": named argument",
		"= value of a name",
		"=> function body",
		"; end of a statement",
		", separator",
		". member",
		"+ addition",
		"* multiplication",
		"@ annotation",
		"'' string",
		"$ interpolation",
	],
	"4 Dioxus": [
		"#[] attribute",
		"{} block",
		"{} element",
		"{} interpolation",
		"() list of parameters or arguments",
		": type",
		": value of an attribute",
		"-> return type",
		"= value of a name",
		"+= addition to a value",
		"* multiplication",
		"|| parameters of a closure",
		"! macro call",
		", separator",
		"; end of a statement",
		". member",
		'"" string',
	],
};

type Measure = {
	characters: number;
	lines: number;
	punctuation: number;
	operators: number;
	abbreviations: number;
	complexity: number;
	readability: number;
	symbols: string;
};

/** The special characters of a piece of code (outside the text of strings and comments), and its words. */
function scan(code: string, language: string, special: string[], words: string[]) {
	const comment = language === "fa" ? "--" : "//";
	const dart = language === "flutter";
	let index = 0;
	while (index < code.length) {
		const rest = code.slice(index);
		const character = code[index];
		if (rest.startsWith(comment)) {
			// the marker counts, the text of the comment does not
			special.push(...comment);
			const end = code.indexOf("\n", index);
			index = end < 0 ? code.length : end;
		} else if (character === '"' || character === "`" || (character === "'" && dart)) {
			const end = code.indexOf(character, index + 1);
			const text = code.slice(index + 1, end);
			special.push(character, character);
			// in a string, only the interpolations are syntax
			// ponytail: a Svelte string is read as an attribute (`{}` interpolates); its script holds no brace in a string
			const interpolation =
				character === "`"
					? /\$\{([^}]*)\}/g
					: dart
						? /\$\{([^}]*)\}|\$(\w+)/g
						: language === "go"
							? /%()/g
							: /\{([^}]*)\}/g;
			if (character === "`" || !language.startsWith("ts")) {
				for (const match of text.matchAll(interpolation)) {
					const inside = match[1] ?? match[2];
					special.push(...match[0].replace(inside, ""));
					scan(inside, language, special, words);
				}
			}
			index = end + 1;
		} else if (/[A-Za-z_]/.test(character)) {
			const [identifier] = /^\w+/.exec(rest)!;
			words.push(...(identifier.match(/[A-Z]?[a-z]+\d*|[A-Z]+\d*/g) ?? []));
			index += identifier.length;
		} else if (/\d/.test(character)) {
			// the decimal point of a number is not an operator
			index += /^\d+(\.\d+)?/.exec(rest)![0].length;
		} else {
			if (/\S/.test(character)) {
				special.push(character);
			}
			index += 1;
		}
	}
}

function measure(code: string, language: string, key: string): Measure {
	const lines = code.split("\n");
	// an indentation level is one character, and the spaces that align code are not counted
	const characters =
		lines.reduce((sum, line) => sum + line.replace(/(?<=\S) {2,}/g, " ").length, 0) +
		lines.length -
		1;

	const special: string[] = [];
	const words: string[] = [];
	scan(code, language, special, words);

	const operators = OPERATORS[key];
	if (!operators) {
		throw new Error(`The operators of "${key}" are not listed`);
	}
	const found = new Set(special);
	const listed = new Set(operators.flatMap((operator) => [...operator.split(" ")[0]]));
	const unlisted = [...found].filter((character) => !listed.has(character));
	const absent = [...listed].filter((character) => !found.has(character));
	if (unlisted.length > 0 || absent.length > 0) {
		throw new Error(
			`The operators of "${key}" don't match its code: not listed: ${unlisted.join(" ") || "none"}; listed but absent: ${absent.join(" ") || "none"}`,
		);
	}

	const abbreviations = words.filter((word) => ABBREVIATIONS.has(word.toLowerCase())).length;
	const complexity =
		characters + 4 * lines.length + 4 * special.length + 10 * abbreviations + 10 * operators.length;

	return {
		characters,
		lines: lines.length,
		punctuation: special.length,
		operators: operators.length,
		abbreviations,
		complexity,
		readability: 10_000 / complexity,
		symbols: [...found].sort().join(" "),
	};
}

type Column = Record<(typeof COUNTS)[number]["key"] | "readability", number> & { name: string };

/** The counts of the formula, in its order: the lowest is the best. */
const COUNTS = [
	{ key: "characters", label: "Characters" },
	{ key: "lines", label: "Lines" },
	{ key: "punctuation", label: "Punctuation" },
	{ key: "abbreviations", label: "Abbreviations" },
	{ key: "operators", label: "Operators" },
	{ key: "complexity", label: "Complexity" },
] as const;

/**
 * A table with one column per language and one line per measure. The best result of a line is
 * in bold, unless they are all equal. The ratio compares the readability with the one of the
 * first column, Fa, which is always `1x`.
 */
function table(columns: Column[], readabilityLabel = "Readability") {
	const line = (
		label: string,
		values: number[],
		best: (...values: number[]) => number,
		format: (value: number, index: number) => string,
	) => {
		const target = values.every((value) => value === values[0]) ? Number.NaN : best(...values);
		const cells = values.map((value, index) =>
			value === target ? `**${format(value, index)}**` : format(value, index),
		);
		return `| ${[label, ...cells].join(" | ")} |`;
	};
	const readabilities = columns.map((column) => column.readability);
	return [
		`| ${["", ...columns.map((column) => column.name)].join(" | ")} |`,
		`| ${["---", ...columns.map(() => "---:")].join(" | ")} |`,
		...COUNTS.map(({ key, label }) =>
			line(
				label,
				columns.map((column) => column[key]),
				Math.min,
				String,
			),
		),
		line(readabilityLabel, readabilities, Math.max, (value) => value.toFixed(2)),
		line(
			"Ratio",
			readabilities.map((value) => value / readabilities[0]),
			Math.max,
			(value, index) => (index === 0 ? "1x" : `${value.toFixed(2)}x`),
		),
	].join("\n");
}

// ─── The cases of the article ───────────────────────────────────────────────

const article = readFileSync(ARTICLE, "utf-8");
const cases = article
	.split(/^## /m)
	.filter((section) => section.startsWith("Case "))
	.map((section, index) => ({
		title: section.split("\n")[0],
		blocks: [...section.matchAll(/^```(\w+)\n([\s\S]*?)\n```$/gm)].map(([, language, code]) => {
			if (/^ /m.test(code)) {
				throw new Error(`"${section.split("\n")[0]}" (${language}) must be indented with tabs`);
			}
			const name = LANGUAGES[language];
			return { name, ...measure(code, language, `${index + 1} ${name}`) };
		}),
	}));

const tables = cases.map(({ blocks }) => table(blocks));

/** The totals of a group of cases that compare the same languages: the readability is their average. */
function totals(group: typeof cases) {
	return table(
		group[0].blocks.map(({ name }) => {
			const blocks = group.map((entry) => entry.blocks.find((block) => block.name === name)!);
			const sum = (key: (typeof COUNTS)[number]["key"] | "readability") =>
				blocks.reduce((total, block) => total + block[key], 0);
			return {
				name,
				...(Object.fromEntries(COUNTS.map(({ key }) => [key, sum(key)])) as Omit<
					Column,
					"name" | "readability"
				>),
				readability: sum("readability") / blocks.length,
			};
		}),
		"Readability (average)",
	);
}

const languagesOf = (entry: (typeof cases)[number]) =>
	entry.blocks.map((block) => block.name).join();
for (const languages of new Set(cases.map(languagesOf))) {
	const group = cases.filter((entry) => languagesOf(entry) === languages);
	// the totals of a single case would repeat its table
	if (group.length > 1) {
		tables.push(totals(group));
	}
}

if (process.argv.includes("--print")) {
	for (const { title, blocks } of cases) {
		console.log(`\n${title}`);
		for (const block of blocks) {
			console.log(`  ${block.name.padEnd(10)} ${block.symbols}`);
		}
	}
	console.log(`\n${tables.join("\n\n")}`);
} else {
	const outdated = tables.filter((expected) => !article.includes(expected));
	if (outdated.length > 0) {
		console.error(
			`These tables of the article are missing or outdated:\n\n${outdated.join("\n\n")}`,
		);
		process.exit(1);
	}
	console.log(`✓ the ${tables.length} tables of the article match its code`);
}
