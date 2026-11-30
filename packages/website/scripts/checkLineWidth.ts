/**
 * Checks that the code blocks of the articles and of the guides fit in 80 columns, a tab
 * counting for 4: wider lines get a horizontal scroll bar on the website.
 *
 * Blocks without a language (compiler output, which can't be broken) are skipped, and so is
 * the syntax article, whose code is measured by `syntaxScore.ts`: breaking it changes the scores.
 */
import { Glob } from "bun";

const WIDTH = 80;
const root = `${import.meta.dir}/../../..`;
const patterns = ["packages/website/articles/*.md", "documentation/guides/*.md"];
const skipped = ["packages/website/articles/how-to-design-a-programming-language-the-syntax.md"];

const errors: Array<string> = [];

for (const pattern of patterns) {
	for await (const path of new Glob(pattern).scan(root)) {
		if (skipped.includes(path)) continue;
		const lines = (await Bun.file(`${root}/${path}`).text()).split("\n");
		let language: string | undefined;
		lines.forEach((line, index) => {
			const fence = line.match(/^\s*```(\S*)/);
			if (fence) {
				language = language === undefined ? fence[1] : undefined;
				return;
			}
			const width = line.replaceAll("\t", "    ").length;
			if (language && width > WIDTH) {
				errors.push(`${path}:${index + 1}: ${width} columns`);
			}
		});
	}
}

if (errors.length > 0) {
	console.error(`Code lines wider than ${WIDTH} columns (a tab counts for 4):`);
	for (const error of errors) console.error(`  ${error}`);
	console.error("Break them: see “Code examples” in AGENTS.md.");
	process.exit(1);
}
console.log(`✓ the code of the articles and guides fits in ${WIDTH} columns`);
