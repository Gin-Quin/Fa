/**
 * The articles, sorted by date, the most recent first.
 * Each one is a Markdown file of the `articles/` folder of this package, named after its slug.
 * Its title is its first heading, its description is its first paragraph, and its cover is
 * `static/articles/<slug>/cover.webp`.
 */
export const articles: Array<{ slug: string; date: string; series?: string }> = [
	{
		slug: "do-we-still-need-a-new-programming-language",
		date: "2026-12-01",
	},
	{
		slug: "what-typescript-cant-do-but-fa-can",
		date: "2026-11-30",
	},
	{
		slug: "what-makes-a-good-programming-language-when-ai-is-coding",
		date: "2026-11-29",
	},
	{
		slug: "how-to-design-a-programming-language-the-syntax",
		date: "2026-11-28",
		series: "How to design a programming language",
	},
].sort((first, second) => second.date.localeCompare(first.date));
